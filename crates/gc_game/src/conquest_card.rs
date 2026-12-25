//! Conquest's command card (docs/08-ui-ux.md, "Command card"): what the
//! grid offers for a selected building, for workers and in their build
//! menu, and carrying it out. The orders themselves are the simulation's
//! (`Command::Build`, `Train`, `Upgrade`, `CallOff`, `Untrain`, `Rally`,
//! `Gather`, `Construct`, `Trade` and `Clear`), and for a selection of Brood
//! regiments that can cocoon, the `Evolve` buttons.

use std::fmt::Write;

use gc_data::ConquestUnitRecord;
use gc_data::conquest::UNIT_CONSUMED;
use gc_sim::evolve::Evolution;
use gc_sim::gates::GateMode;
use gc_sim::structures::{CANCEL_REFUND_PERCENT, Refusal};
use gc_sim::{
    BuildingId, Command, PlayerCommand, PlayerId, RegimentHandle, Regiments, StructureHandle,
    StructureView, TradePost, UnitId, WallRaise,
};
use gc_ui::hud::{GRID_SLOTS, SlotState};
use glam::Vec2;

use crate::hud::Armed;
use crate::selection::Picked;
use crate::{Running, buildings, from_fx_vec, fx_vec, sounds};

/// A worker's Build button: F, the special slot.
pub const SLOT_BUILD: usize = 7;
/// A worker's Clear button (S): fell the woods and grub out scrub.
const SLOT_CLEAR: usize = 5;
/// A worker's Expand button (D): lay a new main building.
const SLOT_EXPAND: usize = 6;
/// A worker's Work plans button (A): build the walls your side has planned.
const SLOT_WORK_PLANS: usize = 4;
/// A worker's Fell in button (Z), for a faction that fells: clear bank
/// woods into the river.
const SLOT_FELL: usize = 8;
/// A worker's Raft button (C): tip a raft into the river.
const SLOT_DUMP: usize = 10;
/// A building's last slot (V): its tier upgrade, or calling it off.
const SLOT_LAST: usize = GRID_SLOTS - 1;
/// A dam's Spillway button (Q's place; its own key is O).
const SLOT_SPILLWAY: usize = 0;
/// Leave wall (F, free beside R for Formation): a wall piece's or gate's
/// card, and the battle grid of a regiment up on a wall.
const SLOT_LEAVE: usize = SLOT_BUILD;
/// The battle grid's free slots, where a regiment's evolutions go: F (the
/// Ultimate slot, no hero shown) and C (Stakes, which Brood soldiers lack).
const EVOLVE_SLOTS: [usize; 2] = [SLOT_BUILD, 10];
/// A right-click this close to a seep or vein (in tiles) sends workers there.
const NODE_REACH: f32 = 1.5;
/// A right-click this close to a neutral trade post (in tiles) sends
/// caravans there.
const POST_REACH: f32 = 3.0;

/// What one slot of the card does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open the workers' build menu.
    OpenBuild,
    /// The build menu has more buildings than the grid: flip to the other
    /// page.
    MoreBuildings,
    /// Choose ground for the workers to clear.
    Clear,
    /// Choose bank woods for the workers to fell into the river.
    Fell,
    /// Choose the river tile a worker tips a raft into.
    Dump,
    /// Set the selected workers to build the walls your side has planned.
    WorkPlans,
    /// Choose where a worker lays this building.
    Lay(BuildingId),
    /// Queue this regiment at the selected building.
    Train(UnitId),
    /// Start the selected building's tier upgrade into this.
    Upgrade(BuildingId),
    /// Raise the selected wall tile's whole joined stretch to this next
    /// level (the sim pays for every tile now).
    RaiseWall(BuildingId),
    /// Call off the selected building, its upgrade or its study.
    CallOff,
    /// Begin this study (an index into the research table) at the selected
    /// building.
    Research(u8),
    /// Set the selected gate to this mode.
    SetGate(GateMode),
    /// Open the selected dam's spillway, or shut it if it is open.
    Spillway,
    /// Everyone on the selected wall falls back.
    LeaveWall,
    /// Cocoon the selected regiments of the form this unit evolves from,
    /// to come out as this unit.
    Evolve(UnitId),
}

impl Action {
    /// Whether what [`Running::describe_card`] writes beside its name is a
    /// price.
    pub fn priced(self) -> bool {
        matches!(
            self,
            Action::Lay(_)
                | Action::Train(_)
                | Action::Upgrade(_)
                | Action::RaiseWall(_)
                | Action::Evolve(_)
                | Action::Dump
                | Action::Research(_)
        )
    }
}

/// The grid as Conquest fills it: an action per slot. With `whole`, the card
/// is the whole grid (a building, or the build menu); otherwise its actions
/// go over the battle grid.
#[derive(Clone, Copy, Debug)]
pub struct Card {
    pub slots: [Option<Action>; GRID_SLOTS],
    pub whole: bool,
}

impl Running {
    /// The Conquest card for what is selected, if it has one.
    pub fn conquest_card(&self) -> Option<Card> {
        if !self.conquest_match() || self.watching.is_some() {
            return None;
        }
        let mut slots = [None; GRID_SLOTS];
        let structures = self.world.structures()?;
        if let Some(s) = self.picked_structure().and_then(|h| structures.get(h)) {
            let own = s.owner == self.sandbox.side;
            let slots = building_slots(
                s.gate.is_some() && own,
                own && s.gate.is_none() && self.is_wall(s.building),
                (s.finished(), s.upgrading.is_some()),
                structures.upgrade_of(s.building),
                self.trains(s.building),
            );
            let mut slots = slots;
            if own && s.finished() {
                add_studies(
                    &mut slots,
                    self.studies(s.building),
                    s.upgrading.is_none() && self.studying(s.handle).is_some(),
                );
            }
            if own && s.finished() && self.holds_men(s.building) {
                slots[SLOT_LEAVE] = Some(Action::LeaveWall);
            }
            if s.finished() && self.buildings.is_dam(s.building) && self.picked_dam().is_some() {
                slots[SLOT_SPILLWAY] = Some(Action::Spillway);
            }
            return Some(Card { slots, whole: true });
        }
        let focused = self.focused();
        let Some(&worker) = focused.iter().find(|&&h| self.is_worker(h)) else {
            return self.regiment_card();
        };
        let faction = self.world.regiments.get(worker).and_then(|r| {
            self.data
                .conquest_units
                .get(usize::from(r.unit))
                .map(ConquestUnitRecord::faction)
        })?;
        if !self.hud.build_menu {
            slots[SLOT_BUILD] = Some(Action::OpenBuild);
            slots[SLOT_CLEAR] = Some(Action::Clear);
            // Fell in and Raft sit on Brace's and the stakes' keys, so they
            // show only for workers alone, and only by a river.
            if focused.iter().all(|&h| self.is_worker(h)) && self.world.flood().rivers().any() {
                slots[SLOT_FELL] = crate::conquest::clear_style(faction)
                    .fells
                    .then_some(Action::Fell);
                slots[SLOT_DUMP] = Some(Action::Dump);
            }
            slots[SLOT_EXPAND] = self.buildings.expansion(faction).map(Action::Lay);
            slots[SLOT_WORK_PLANS] = self.has_plans().then_some(Action::WorkPlans);
            return Some(Card {
                slots,
                whole: false,
            });
        }
        // A siege ramp is offered only to a Siege's attackers, on a map
        // with ramp sites.
        let ramps = self.ramps_offered();
        let menu =
            (self.buildings.buildable(faction)).filter(|&b| ramps || !self.buildings.is_ramp(b));
        let slots = menu_page(menu, self.hud.build_page);
        Some(Card { slots, whole: true })
    }

    /// Whether your side may lay siege ramps here: the map has ramp sites
    /// and you attack (only attackers build them).
    fn ramps_offered(&self) -> bool {
        !self.world.ramp_sites().is_empty()
            && (self.world.siege_view()).is_some_and(|v| v.attacks(self.sandbox.side))
    }

    /// The card for a selection of fighters: their evolutions, and Leave
    /// wall for any up on one.
    fn regiment_card(&self) -> Option<Card> {
        let evolve = self.evolve_card();
        if self.wall_held().is_none() {
            return evolve;
        }
        let mut slots = evolve.map_or([None; GRID_SLOTS], |c| c.slots);
        // An evolution in that place makes way, to the second's.
        if slots[SLOT_LEAVE].is_some() {
            slots[EVOLVE_SLOTS[1]] = slots[SLOT_LEAVE];
        }
        slots[SLOT_LEAVE] = Some(Action::LeaveWall);
        Some(Card {
            slots,
            whole: false,
        })
    }

    /// The card for a selection of Brood regiments that can evolve: one
    /// button per evolution of the first such regiment's unit (the grid has
    /// room for two), going over the battle grid; not over the made-up hero.
    fn evolve_card(&self) -> Option<Card> {
        if self.hud.hero_shown() {
            return None;
        }
        let side = self.sandbox.side;
        let units = &self.data.conquest_units;
        let focused = self.focused();
        let from = (focused.iter())
            .filter_map(|&h| self.world.regiments.get(h).filter(|r| r.owner == side))
            .map(|r| r.unit)
            .find(|&u| evolutions_of(units, u).next().is_some())?;
        Some(Card {
            slots: evolve_slots(evolutions_of(units, from)),
            whole: false,
        })
    }

    /// The selected regiments of yours that `into` evolves from.
    fn evolvers(&self, into: UnitId) -> impl Iterator<Item = RegimentHandle> + '_ {
        let side = self.sandbox.side;
        let from = (self.data.conquest_units.get(usize::from(into))).map(|u| u.evolves_from);
        (self.selected.regiments().iter().copied()).filter(move |&h| {
            self.world
                .regiments
                .get(h)
                .is_some_and(|r| r.owner == side && Some(r.unit) == from)
        })
    }

    /// What evolving the first selected regiment that can into `into` would
    /// take and give, or why none can: the first refusal. A refusal that is
    /// the player's (tier, chamber, supply) holds for all of them, so the
    /// rest aren't asked.
    fn evolve_quote(&self, into: UnitId) -> Result<Evolution, Refusal> {
        let side = self.sandbox.side;
        let mut first = Refusal::Unknown;
        for (k, h) in self.evolvers(into).enumerate() {
            match self.world.can_evolve(side, h, into) {
                Ok(e) => return Ok(e),
                // These are the regiment's own (the price goes by its
                // soldiers left): another selected one may yet do.
                Err(e @ (Refusal::Busy | Refusal::Unknown | Refusal::Price)) => {
                    if k == 0 {
                        first = e;
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Err(first)
    }

    /// The tooltip of the button that evolves into `into`, into `tip`: what
    /// it is, what the first regiment that can would pay and how long its
    /// cocoon lasts (a full regiment's price if none can).
    fn evolve_tip(&self, into: UnitId, quote: Result<Evolution, Refusal>, tip: &mut String) {
        let (Some(u), Some(name)) = (
            self.data.conquest_units.get(usize::from(into)),
            self.units.names.get(usize::from(into)),
        ) else {
            return;
        };
        let _ = write!(tip, "Cocoon the selected regiments to come out as {name}: ");
        let (grub, marrow) = match quote {
            Ok(e) => {
                let _ = write!(tip, "{} soldiers for ", e.out);
                (e.grub, e.marrow)
            }
            Err(_) => {
                let _ = write!(tip, "a full regiment for ");
                (u32::from(u.cost_grub), u32::from(u.cost_marrow))
            }
        };
        let _ = write!(tip, "{grub} Grub");
        if marrow > 0 {
            let _ = write!(tip, ", {marrow} Marrow");
        }
        if let Ok(e) = quote {
            let secs = crate::faction_powers::cooling_secs(u32::from(e.ticks));
            let _ = write!(tip, ", {secs} s in the cocoon");
        }
        let _ = write!(
            tip,
            ", helpless meanwhile. Needs tier 2 and a Chrysalis Chamber."
        );
    }

    /// Cocoon every selected regiment of the form `into` evolves from that
    /// can; the simulation takes each one's price as it goes.
    fn evolve(&mut self, into: UnitId) {
        let side = self.sandbox.side;
        let commands: Vec<Command> = self
            .evolvers(into)
            .filter(|&h| self.world.can_evolve(side, h, into).is_ok())
            .map(|regiment| Command::Evolve { regiment, into })
            .collect();
        self.orders(commands);
    }

    /// The studies a building of type `building` offers you: the next of
    /// each line it does, in table order.
    fn studies(&self, building: BuildingId) -> impl Iterator<Item = u8> + '_ {
        let side = self.sandbox.side;
        let research = self.world.research();
        let structures = self.world.structures();
        let table = research.map_or(&[][..], |r| r.table());
        (table.iter().enumerate())
            .filter(move |&(i, r)| {
                research.is_some_and(|q| q.next(side, i as u8))
                    && structures.is_some_and(|s| s.grew_from(building, r.building))
            })
            .map(|(i, _)| i as u8)
    }

    /// What building `h` studies and how far it is, in percent.
    pub(crate) fn studying(&self, h: StructureHandle) -> Option<(u8, u8)> {
        self.world.research()?.studying(h)
    }

    /// Study `item`'s name, its level with it where its line has levels.
    pub(crate) fn study_title(&self, item: u8) -> String {
        (self.data.research.get(usize::from(item))).map_or_else(String::new, |r| r.name().into())
    }

    /// Seconds study `item` takes at this match's tempo.
    fn study_secs(&self, item: u8) -> u32 {
        let percent = (self.recording.as_ref())
            .and_then(|r| r.recorder.replay().conquest.as_ref())
            .map_or(100, |c| c.build_percent);
        (self.data.research.get(usize::from(item))).map_or(0, |r| {
            let ticks = (u32::from(r.ticks) * percent / 100).max(1);
            crate::faction_powers::cooling_secs(ticks)
        })
    }

    /// The tooltip of the button that begins study `item`, into `tip`.
    fn study_tip(&self, item: u8, tip: &mut String) {
        use crate::research_words::{effect_of, effect_words, rival};
        let table = self.data.research;
        let Some(r) = table.get(usize::from(item)) else {
            return;
        };
        let effect = effect_of(r);
        let _ = write!(
            tip,
            "Every regiment you have and raise: {}. ",
            effect_words(effect, r.level)
        );
        if effect.leveled() {
            let _ = write!(
                tip,
                "Level {} of {}. ",
                r.level,
                gc_sim::research::MAX_LEVEL
            );
        }
        let _ = write!(tip, "Takes {} s.", self.study_secs(item));
        if let Some(other) = rival(table, usize::from(item)) {
            let _ = write!(tip, " Shuts out {} for good.", table[other].name());
        }
    }

    /// The tooltip of Call off while building `h` studies, into `tip`: what
    /// it stops and what comes back.
    fn stop_study_tip(&self, h: StructureHandle, tip: &mut String) {
        let Some((item, _)) = self.studying(h) else {
            return;
        };
        let Some(r) = self.data.research.get(usize::from(item)) else {
            return;
        };
        let back = |v: u16| u32::from(v) * CANCEL_REFUND_PERCENT / 100;
        let _ = write!(
            tip,
            "Stop studying {} and get {CANCEL_REFUND_PERCENT}% back: {} Grub",
            self.study_title(item),
            back(r.cost_grub)
        );
        if r.cost_marrow > 0 {
            let _ = write!(tip, ", {} Marrow", back(r.cost_marrow));
        }
        tip.push('.');
    }

    /// What a building of type `building` trains: what the simulation lets
    /// it, which is what its whole upgrade chain does (and in a Siege an
    /// attacker's camp, the siege kit too).
    pub(crate) fn trains(&self, building: BuildingId) -> impl Iterator<Item = UnitId> + '_ {
        let side = self.sandbox.side;
        (0..self.data.conquest_units.len() as UnitId)
            .filter(move |&u| self.world.trains(side, building, u))
    }

    /// The selected regiments that are workers.
    pub fn selected_workers(&self) -> impl Iterator<Item = RegimentHandle> + '_ {
        let (regiments, units) = (&self.world.regiments, &self.data.conquest_units);
        (self.selected.regiments().iter().copied()).filter(|&h| is_worker(regiments, units, h))
    }

    /// Whether something is selected and all of it is workers.
    pub fn selection_all_workers(&self) -> bool {
        !self.selected.regiments().is_empty()
            && self.selected_workers().count() == self.selected.regiments().len()
    }

    /// The selected worker nearest `spot`.
    pub fn nearest_worker(&self, spot: Vec2) -> Option<RegimentHandle> {
        self.nearest_to(self.selected_workers(), spot)
    }

    /// Whichever of the regiments `from` stands nearest `spot`.
    pub(crate) fn nearest_to(
        &self,
        from: impl Iterator<Item = RegimentHandle>,
        spot: Vec2,
    ) -> Option<RegimentHandle> {
        let regiments = &self.world.regiments;
        let dist = |h| {
            regiments
                .position(h)
                .map_or(f32::MAX, |p| from_fx_vec(p).distance(spot))
        };
        from.min_by(|&a, &b| dist(a).total_cmp(&dist(b)))
    }

    /// Whether your side has walls planned (blueprints) to work.
    pub fn has_plans(&self) -> bool {
        let side = self.sandbox.side;
        self.world.plans().iter().any(|p| p.owner == side)
    }

    /// The selected workers go to work your side's plans: each takes the
    /// nearest planned tile whenever it has nothing else to do.
    pub fn work_plans(&mut self) {
        let workers: Vec<RegimentHandle> = self.selected_workers().collect();
        if workers.is_empty() {
            return;
        }
        if !self.has_plans() {
            return self.refuse("Your side has nothing planned.".into());
        }
        let n = workers.len();
        self.orders(
            workers
                .into_iter()
                .map(|regiment| Command::WorkPlan { regiment }),
        );
        self.tell(format!(
            "{n} {} set to your planned walls. Any other order stops {}.",
            buildings::plural(n, "worker", "workers"),
            buildings::plural(n, "it", "them"),
        ));
    }

    /// Whether `building` is a wall drawn as a line.
    pub fn is_wall(&self, building: BuildingId) -> bool {
        self.buildings.is_wall(building)
    }

    /// Open or close the workers' build menu; it opens only for workers.
    /// Opening it puts down an armed order; closing it puts down a building
    /// chosen to lay.
    pub fn set_build_menu(&mut self, open: bool) {
        if open && self.selected_workers().next().is_none() {
            return;
        }
        self.hud.build_menu = open;
        self.hud.build_page = false;
        if open || matches!(self.hud.armed, Some(Armed::Lay(_) | Armed::Wall(..))) {
            self.hud.armed = None;
        }
    }

    /// What raising the selected wall's stretch would take, if `action`
    /// raises one: asked of the simulation once, for the check and the label.
    fn wall_raise(&self, action: Action) -> Option<Result<WallRaise, Refusal>> {
        let Action::RaiseWall(_) = action else {
            return None;
        };
        let h = self.picked_structure()?;
        Some(self.world.wall_level(self.sandbox.side, h))
    }

    /// Why `action` can't be done now, if it can't: the simulation's own
    /// check, in the panel's words. `raise` is `wall_raise(action)`.
    fn blocked(
        &self,
        action: Action,
        raise: Option<Result<WallRaise, Refusal>>,
    ) -> Option<&'static str> {
        let side = self.sandbox.side;
        let structure = self.picked_structure();
        if action == Action::LeaveWall {
            return self.fall_back_quote().err();
        }
        if let Action::Lay(b) = action
            && nothing_to_research(
                &self.buildings,
                self.data.conquest_units,
                self.world.research().map_or(&[], |r| r.table()),
                b,
            )
        {
            return Some("Nothing to research here yet");
        }
        if let Action::Research(item) = action {
            let refusal = self.world.can_research(side, structure?, item).err()?;
            return Some(study_why(refusal));
        }
        match action {
            // A wall can be armed while broke, to plan blueprints.
            Action::Lay(b) => match self.world.may_lay(side, b) {
                Err(Refusal::Price) if self.is_wall(b) => None,
                r => r.err(),
            },
            Action::Train(u) => {
                (self.train_target(u)).and_then(|h| self.world.can_train(side, h, u).err())
            }
            Action::Upgrade(_) => structure.and_then(|h| self.world.can_upgrade(side, h).err()),
            Action::RaiseWall(_) => match raise {
                Some(Err(e)) => Some(e),
                Some(Ok(w)) if !w.afford => Some(Refusal::Price),
                _ => None,
            },
            Action::Evolve(u) => self.evolve_quote(u).err(),
            Action::Dump => self
                .world
                .bank(side)
                .is_some_and(|b| b.grub < gc_sim::rivers::debris::RAFT_GRUB)
                .then_some(Refusal::Price),
            Action::OpenBuild
            | Action::MoreBuildings
            | Action::Clear
            | Action::Fell
            | Action::WorkPlans
            | Action::CallOff
            | Action::Research(_)
            | Action::SetGate(_)
            | Action::LeaveWall => None,
            // Its words are `spillway_why`'s; this only greys the button.
            Action::Spillway => self.spillway_refusal(),
        }
        .map(buildings::why)
    }

    /// Each slot of `card` as the grid shows it: its name into `labels`,
    /// its price or other second line into `details`, and whether it can be
    /// pressed.
    pub fn describe_card(
        &self,
        card: &Card,
        labels: &mut [String; GRID_SLOTS],
        details: &mut [String; GRID_SLOTS],
        tips: &mut [String; GRID_SLOTS],
        held: &mut [Held; GRID_SLOTS],
    ) -> [SlotState; GRID_SLOTS] {
        *held = Default::default();
        let mut states = [SlotState::Off; GRID_SLOTS];
        let raise = (card.slots.iter().flatten()).find_map(|&a| self.wall_raise(a));
        let gate_mode = self.gate_mode();
        for (i, action) in card.slots.iter().enumerate() {
            let (label, detail) = (&mut labels[i], &mut details[i]);
            label.clear();
            detail.clear();
            tips[i].clear();
            let Some(action) = *action else {
                continue;
            };
            let mut cost = [0; 2];
            match action {
                Action::OpenBuild => {
                    label.push_str("Build");
                    detail.push_str("{BuildMenu}");
                }
                Action::Clear => {
                    label.push_str("Clear");
                    detail.push_str("{Slot6}");
                }
                Action::Fell => {
                    label.push_str("Fell in");
                    detail.push_str("{Slot9}");
                }
                Action::Dump => {
                    label.push_str("Raft");
                    cost = price(detail, gc_sim::rivers::debris::RAFT_GRUB, 0u32);
                }
                Action::WorkPlans => {
                    label.push_str("Plans");
                    detail.push_str("{Slot5}");
                }
                Action::MoreBuildings => {
                    label.push_str(if self.hud.build_page { "Back" } else { "More" });
                }
                Action::Lay(b) => {
                    if let Some(s) = self.buildings.stats.get(usize::from(b)) {
                        cost = price(detail, s.cost_grub, s.cost_marrow);
                    }
                    label.push_str(if self.buildings.is_bridge(b) {
                        "Bridge"
                    } else if self.buildings.is_dam(b) {
                        "Dam"
                    } else if self.buildings.is_ramp(b) {
                        "Ramp"
                    } else if self.buildings.stats[usize::from(b)].role
                        == gc_sim::structures::Role::Stakes
                    {
                        "Stakes"
                    } else if self.buildings.stats[usize::from(b)].role
                        == gc_sim::structures::Role::Barricade
                    {
                        "Barricade"
                    } else {
                        self.buildings.name(b)
                    });
                }
                Action::Upgrade(b) => {
                    if let Some(s) = self.buildings.stats.get(usize::from(b)) {
                        cost = price(detail, s.cost_grub, s.cost_marrow);
                        if self.buildings.is_gate(b) {
                            label.push_str("Gatehouse");
                        } else {
                            let _ = write!(label, "Tier {}", s.tier);
                        }
                    }
                }
                Action::RaiseWall(_) => {
                    // The whole stretch is paid at once, so its full price
                    // shows even when the side can't afford it yet.
                    if let Some(Ok(w)) = raise {
                        cost = price(detail, w.grub, w.marrow);
                    }
                    label.push_str("Raise");
                }
                Action::Train(u) => {
                    // A fallen hero's revive is priced by its level.
                    if let Some((g, m)) = self.world.price_of(self.sandbox.side, u) {
                        cost = price(detail, g, m);
                    } else if let Some(r) = self.data.conquest_units.get(usize::from(u)) {
                        cost = price(detail, r.cost_grub, r.cost_marrow);
                    }
                    label.push_str(self.units.names.get(usize::from(u)).map_or("", |n| n));
                    if let Some(note) = self.kept_note(u) {
                        tips[i] = note;
                    }
                }
                Action::Evolve(u) => {
                    let quote = self.evolve_quote(u);
                    match (quote, self.data.conquest_units.get(usize::from(u))) {
                        (Ok(e), _) => cost = price(detail, e.grub, e.marrow),
                        (Err(_), Some(r)) => cost = price(detail, r.cost_grub, r.cost_marrow),
                        (Err(_), None) => {}
                    }
                    label.push_str(self.units.names.get(usize::from(u)).map_or("", |n| n));
                    self.evolve_tip(u, quote, &mut tips[i]);
                }
                Action::CallOff => {
                    label.push_str("Cancel");
                    let _ = write!(detail, "{CANCEL_REFUND_PERCENT}%");
                    if let Some(h) = self.picked_structure() {
                        self.stop_study_tip(h, &mut tips[i]);
                    }
                }
                Action::Research(item) => {
                    if let Some(r) = self.data.research.get(usize::from(item)) {
                        cost = price(detail, r.cost_grub, r.cost_marrow);
                    }
                    label.push_str(&self.study_title(item));
                    self.study_tip(item, &mut tips[i]);
                }
                Action::SetGate(mode) => label.push_str(gate_name(mode)),
                Action::LeaveWall => {
                    label.push_str("Leave wall");
                    detail.push_str("{Slot8}");
                    tips[i] = self.fall_back_quote().map_or_else(
                        |_| "Everyone of yours on this wall falls back.".into(),
                        |(_, words)| words,
                    );
                }
                Action::Spillway => {
                    label.push_str(if self.spillway_open() {
                        "Close"
                    } else {
                        "Spillway"
                    });
                    detail.push_str("{ArmyShape}");
                    tips[i] = self.spillway_tip();
                }
            }
            let action_raise = raise.filter(|_| matches!(action, Action::RaiseWall(_)));
            let armed = match action {
                Action::Lay(b) => {
                    matches!(self.hud.armed, Some(Armed::Lay(a) | Armed::Wall(a, _)) if a == b)
                }
                Action::Clear => self.hud.armed == Some(Armed::Clear),
                Action::Fell => self.hud.armed == Some(Armed::Fell),
                Action::Dump => self.hud.armed == Some(Armed::Dump),
                // The mode it is set to now.
                Action::SetGate(mode) => gate_mode == Some(mode),
                _ => false,
            };
            let refusal = self.blocked(action, action_raise);
            held[i] = self.held(action, cost, refusal);
            states[i] = if armed {
                SlotState::Armed
            } else if refusal.is_some() {
                SlotState::Blocked
            } else {
                SlotState::Ready
            };
        }
        states
    }

    /// What keeps a button that costs `cost` (Grub, Marrow) from being had,
    /// where `refusal` is what the simulation would say to it.
    fn held(&self, action: Action, cost: [u32; 2], refusal: Option<&str>) -> Held {
        let bank = self.world.bank(self.sandbox.side);
        let have = bank.map_or(cost, |b| [b.grub, b.marrow]);
        let short = [have[0] < cost[0], have[1] < cost[1]];
        let (why, lock) = match refusal {
            Some(why) if why == buildings::why(Refusal::Tier) => {
                let tier = match action {
                    Action::Lay(b) | Action::Upgrade(b) => {
                        self.buildings.stats.get(usize::from(b)).map(|s| s.tier)
                    }
                    Action::Train(u) | Action::Evolve(u) => {
                        (self.data.conquest_units.get(usize::from(u))).map(|r| r.tier)
                    }
                    Action::Research(i) => (self.data.research.get(usize::from(i))).map(|r| r.tier),
                    _ => None,
                };
                (why.into(), Some(tier.unwrap_or(0)))
            }
            // Something else is in the way, whatever the stores hold.
            Some(why) if why != buildings::why(Refusal::Price) => (why.into(), Some(0)),
            Some(why) => (short_words(have, cost).unwrap_or_else(|| why.into()), None),
            None => (short_words(have, cost).unwrap_or_default(), None),
        };
        Held { short, lock, why }
    }

    /// Carry out the card's slot `slot`; false if the card has nothing there
    /// and the battle grid should have it.
    pub fn card_press(&mut self, slot: usize) -> bool {
        // A hamlet's parley panel, a company's card or the Rob button takes
        // the first row of the grid.
        if self.parley_press(slot) || self.company_press(slot) || self.rob_press(slot) {
            return true;
        }
        let Some(card) = self.conquest_card() else {
            return false;
        };
        let Some(action) = card.slots[slot] else {
            return card.whole;
        };
        if action == Action::Spillway {
            self.spillway_press();
            return true;
        }
        if let Some(why) = self.blocked(action, self.wall_raise(action)) {
            self.refuse(why.into());
            return true;
        }
        match action {
            Action::LeaveWall => {
                if let Ok((structure, _)) = self.fall_back_quote() {
                    self.order(Command::LeaveWall { structure });
                }
                return true;
            }
            Action::OpenBuild => {
                self.set_build_menu(true);
                return true;
            }
            Action::Clear | Action::Fell | Action::Dump => {
                let (armed, said) = match action {
                    Action::Clear => (Armed::Clear, "Drag over the ground to clear."),
                    Action::Fell => (
                        Armed::Fell,
                        "Drag over bank woods: they fall into the river and ride it down.",
                    ),
                    _ => (Armed::Dump, "Click running river to tip a raft in."),
                };
                // Pressing it again puts it down.
                if self.hud.armed == Some(armed) {
                    self.hud.armed = None;
                } else {
                    self.hud.armed = Some(armed);
                    self.tell(said.into());
                }
                return true;
            }
            Action::MoreBuildings => {
                self.hud.build_page = !self.hud.build_page;
                return true;
            }
            Action::WorkPlans => {
                self.work_plans();
                return true;
            }
            Action::Lay(b) if self.is_wall(b) => {
                // Pressing it again puts it down.
                if matches!(self.hud.armed, Some(Armed::Wall(a, _)) if a == b) {
                    self.hud.armed = None;
                } else {
                    self.arm_wall(b);
                    self.tell(if self.buildings.is_dam(b) {
                        format!(
                            "Click or drag from one bank to the other: a {} goes straight across a river ([ ] width)",
                            self.buildings.name(b)
                        )
                    } else if self.buildings.is_bridge(b) {
                        format!(
                            "Drag from the near bank to the far bank: a {} bends gently ([ ] width)",
                            self.buildings.name(b)
                        )
                    } else if self.buildings.is_ramp(b) {
                        format!(
                            "Drag or click from the foot of a ramp site to its top: the {} is laid across the whole site",
                            self.buildings.name(b)
                        )
                    } else {
                        format!(
                            "Drag to draw a {} as a curve, or click where it starts and bends",
                            self.buildings.name(b)
                        )
                    });
                }
                return true;
            }
            Action::Lay(b) => {
                // Pressing it again puts it down.
                if self.hud.armed == Some(Armed::Lay(b)) {
                    self.hud.armed = None;
                } else {
                    self.hud.armed = Some(Armed::Lay(b));
                    self.tell(format!(
                        "Where should the {} go? R or the wheel turns it",
                        self.buildings.name(b)
                    ));
                }
                return true;
            }
            Action::RaiseWall(_) => {
                if let Some(structure) = self.picked_structure() {
                    self.raise_wall(structure);
                }
                return true;
            }
            Action::Evolve(into) => {
                self.evolve(into);
                return true;
            }
            Action::Train(_)
            | Action::Upgrade(_)
            | Action::CallOff
            | Action::SetGate(_)
            | Action::Research(_)
            | Action::Spillway => {}
        }
        // The rest are the selected building's.
        let Some(structure) = self.picked_structure() else {
            return true;
        };
        if let Action::Train(unit) = action {
            let now = std::time::Instant::now();
            if let Some(structure) = self.train_target(unit) {
                let length = self.queue_length(structure, now) + 1;
                self.hands.promised.note(structure, length, now);
                self.order(Command::Train { structure, unit });
            }
            return true;
        }
        if let Action::SetGate(mode) = action {
            // Every gate selected takes the setting.
            let structures = self.selected.structures().to_vec();
            self.orders(
                (structures.into_iter()).map(|structure| Command::SetGate { structure, mode }),
            );
            return true;
        }
        self.order(match action {
            Action::Upgrade(_) => Command::Upgrade { structure },
            Action::Research(item) => Command::Research { structure, item },
            _ => Command::CallOff { structure },
        });
        true
    }

    /// Raise the stretch of wall joined to tile `structure` a level, naming
    /// your nearest idle worker to go and work along it. A grown wall grows
    /// by itself, so it names none.
    fn raise_wall(&mut self, structure: StructureHandle) {
        let side = self.sandbox.side;
        let Some(structures) = self.world.structures() else {
            return;
        };
        let Some(s) = structures.get(structure) else {
            return;
        };
        let spot = buildings::centre_of(s.tile, s.width, s.depth);
        let by_hand = structures.raised_by_hand(s.building);
        let regiment = if by_hand {
            self.nearest_idle_worker(side, spot)
        } else {
            None
        };
        self.order(Command::RaiseWall {
            structure,
            regiment,
        });
        if by_hand && regiment.is_none() {
            self.tell("Paid: send a worker to raise it (right-click the wall).".into());
        }
    }

    /// `side`'s idle worker nearest `spot`, if it has one.
    fn nearest_idle_worker(&self, side: PlayerId, spot: Vec2) -> Option<RegimentHandle> {
        self.nearest_to(self.world.idle_workers(side), spot)
    }

    /// The `U` key: raises the selected wall if that is what the card
    /// offers; false if it has nothing to raise (U then opens the guide).
    pub fn raise_key(&mut self) -> bool {
        let raises = matches!(
            self.conquest_card().map(|c| c.slots[SLOT_LAST]),
            Some(Some(Action::RaiseWall(_)))
        );
        raises && self.card_press(SLOT_LAST)
    }

    /// The selected building with the longest queue takes the last regiment
    /// off it.
    pub fn untrain(&mut self) {
        if self.watching.is_some() {
            return;
        }
        let buildings = self.selected.structures();
        let now = std::time::Instant::now();
        let longest =
            crate::selection::longest_queue(buildings.iter().map(|&h| self.queue_length(h, now)));
        if let Some(structure) = longest.map(|i| buildings[i]).or(self.picked_structure()) {
            self.order(Command::Untrain { structure });
        }
    }

    /// The click after choosing a building to lay: the selected worker
    /// nearest the spot lays it there. Shift keeps the building chosen.
    pub fn finish_laying(&mut self, building: BuildingId) {
        let Some((stats, tile, why)) = self.building_placement(building) else {
            return;
        };
        if let Some(why) = why {
            self.refuse(why.into());
            return;
        }
        let turn = self.sandbox.building_turn;
        let (width, depth) = stats.size(turn);
        let spot = buildings::centre_of(tile, width, depth);
        let Some(regiment) = self.nearest_worker(spot) else {
            return;
        };
        self.order(Command::Build {
            regiment,
            building,
            tile: (tile.0 as i16, tile.1 as i16),
            turn,
        });
        if !self.input.shift {
            self.set_build_menu(false);
        }
    }

    /// The selected dam you work, as its place in the rivers' list: your
    /// own, or in a Siege the one whose holding you hold.
    fn picked_dam(&self) -> Option<usize> {
        let rivers = self.world.flood().rivers();
        let k = rivers.dam_of(self.picked_structure()?)?;
        self.world.works_dam(self.sandbox.side, k).then_some(k)
    }

    /// The selected dam you built or work, as its place in the rivers'
    /// list: its builder still sees how full it is after losing it.
    fn picked_dam_of_ours(&self) -> Option<usize> {
        let rivers = self.world.flood().rivers();
        let k = rivers.dam_of(self.picked_structure()?)?;
        let side = self.sandbox.side;
        (rivers.dams()[k].owner() == side || self.world.works_dam(side, k)).then_some(k)
    }

    /// Whether the selected dam's spillway is open.
    fn spillway_open(&self) -> bool {
        let rivers = self.world.flood().rivers();
        self.picked_dam().is_some_and(|k| rivers.dams()[k].open())
    }

    /// Why the selected dam's spillway can't be opened (or shut) now.
    fn spillway_refusal(&self) -> Option<Refusal> {
        let h = self.picked_structure()?;
        let open = !self.spillway_open();
        self.world.spillway_refusal(self.sandbox.side, h, open)
    }

    /// The refusal in the panel's words, with the cooling time.
    fn spillway_why(&self) -> Option<String> {
        let why = self.spillway_refusal()?;
        let rivers = self.world.flood().rivers();
        let cooling = self.picked_dam().map(|k| rivers.dams()[k].cooldown());
        Some(match (why, cooling) {
            (Refusal::Cooling, Some(secs)) => format!("Cooling down: {secs} s"),
            _ => buildings::why(why).into(),
        })
    }

    /// The Spillway button's tooltip: what it does, or why it can't.
    fn spillway_tip(&self) -> String {
        if let Some(why) = self.spillway_why() {
            return why;
        }
        if self.spillway_open() {
            "Shut the spillway: the reservoir fills again.".into()
        } else {
            let rivers = self.world.flood().rivers();
            let lead = self
                .picked_dam()
                .map_or(gc_sim::rivers::WARNING_SECONDS, |k| {
                    rivers.spill_lead_seconds(k)
                });
            format!(
                "Open the spillway: a flood comes down the river below in about {lead} s. O does the same."
            )
        }
    }

    /// Open the selected dam's spillway, or shut it; say why if it won't.
    fn spillway_press(&mut self) {
        if let Some(why) = self.spillway_why() {
            return self.refuse(why);
        }
        let Some(structure) = self.picked_structure() else {
            return;
        };
        let open = !self.spillway_open();
        self.order(Command::Spillway { structure, open });
    }

    /// The `O` key: opens or shuts the selected dam's spillway. Whether a
    /// dam of yours was selected (else O is the army shape's).
    pub fn spillway_key(&mut self) -> bool {
        let ours = self.conquest_match() && self.watching.is_none() && self.picked_dam().is_some();
        if ours {
            self.spillway_press();
        }
        ours
    }

    /// The selected dam's card lines: how full its reservoir is (once it
    /// holds), what that comes to in words, and a note on the spillway.
    pub fn dam_lines(&self) -> Option<(Option<f32>, String, Option<String>)> {
        if let Some(line) = self.picked_structure().and_then(|h| self.broken_line(h)) {
            return Some((None, line, None));
        }
        let k = self.picked_dam_of_ours()?;
        let rivers = self.world.flood().rivers();
        let dam = &rivers.dams()[k];
        if !dam.holding() {
            return Some((
                None,
                "Not holding yet: finish every tile over the river".into(),
                None,
            ));
        }
        let crest = f32::from(gc_sim::rivers::dams::DAM_CREST);
        let level = f32::from(rivers.dam_level(k)) / crest;
        let percent = (level * 100.0).round() as u32;
        let secs = rivers.dam_fill_seconds(k);
        let line = if secs == 0 {
            format!("Reservoir {percent}%, full")
        } else {
            format!("Reservoir {percent}%, full in about {secs} s")
        };
        Some((
            Some(level),
            line,
            dam.open().then(|| "Spillway open".into()),
        ))
    }

    /// What the card of a broken dam of yours says, if `h` is a tile of one:
    /// what mending it takes, or why it can't be mended now.
    fn broken_line(&self, h: StructureHandle) -> Option<String> {
        let m = self.world.dam_mending(self.sandbox.side, h)?;
        match m.refused {
            // Not yours.
            Some(Refusal::Unknown) => None,
            Some(why) => Some(format!("Broken dam: {}", mend_why(why))),
            None => {
                let n = m.gap.len() as u32;
                Some(format!(
                    "Broken dam: send a worker to mend it ({n} {}, {})",
                    buildings::plural(n as usize, "tile", "tiles"),
                    buildings::price_text(m.grub, m.marrow)
                ))
            }
        }
    }

    /// The broken dam of yours under the cursor, as the tile there and why
    /// it can't be mended now, if it can't.
    fn broken_under_cursor(&self) -> Option<(StructureHandle, Option<Refusal>)> {
        let side = self.sandbox.side;
        if self.world.flood().rivers().broken_dams().is_empty() {
            return None;
        }
        let h = self.building_under_cursor(|o| o == side)?;
        let m = self.world.dam_mending(side, h)?;
        Some((h, m.refused))
    }

    /// The line under the cursor over a broken dam of yours with workers
    /// selected.
    pub fn mend_hint(&self) -> Option<String> {
        if !self.conquest_match() || !self.selection_all_workers() {
            return None;
        }
        Some(match self.broken_under_cursor()?.1 {
            None => "Right-click to mend the dam".into(),
            Some(why) => mend_why(why).into(),
        })
    }

    /// How the selected building is set, if it is a gate.
    pub fn gate_mode(&self) -> Option<GateMode> {
        self.world.structures()?.get(self.picked_structure()?)?.gate
    }

    /// Whether `s` is a finished building of yours that shoots.
    fn own_tower(&self, s: &StructureView) -> bool {
        s.owner == self.sandbox.side
            && s.finished()
            && (self.buildings.stats.get(usize::from(s.building)))
                .is_some_and(|b| b.attack.is_some())
    }

    /// The regiment your tower `h` was told to shoot first, if any.
    pub fn tower_focus(&self, h: StructureHandle) -> Option<RegimentHandle> {
        self.world.structures()?.focus_of(h)
    }

    /// A right-click with one of your finished towers selected: it shoots
    /// the enemy regiment clicked (`body` if one was hit, else the one at
    /// `at`) first, or chooses for itself again if the click was on open
    /// ground. Returns whether the tower took it.
    pub fn tower_right_click(&mut self, body: Option<RegimentHandle>, at: Option<Vec2>) -> bool {
        if !self.conquest_match() || self.watching.is_some() {
            return false;
        }
        let Some(structure) = self.picked_structure() else {
            return false;
        };
        if !(self.world.structures().and_then(|s| s.get(structure)))
            .is_some_and(|s| self.own_tower(&s))
        {
            return false;
        }
        let side = self.sandbox.side;
        let target = body
            .filter(|&h| {
                (self.world.regiments.get(h)).is_some_and(|r| self.world.hostile(side, r.owner))
                    && self.world.sees(side, h)
            })
            .or_else(|| at.and_then(|p| self.enemy_at(p)));
        if target.is_some() {
            self.attack_mark = target.map(|h| (h, std::time::Instant::now()));
            self.ui_sound(sounds::UiSound::Attack);
        }
        let towers: Vec<StructureHandle> = (self.selected.structures().iter().copied())
            .filter(|&h| {
                let s = self.world.structures().and_then(|s| s.get(h));
                s.is_some_and(|s| self.own_tower(&s))
            })
            .collect();
        self.orders(
            (towers.into_iter()).map(|structure| Command::FocusTower { structure, target }),
        );
        true
    }

    /// The wall of yours under the mouse that some of the selection could
    /// man, with how many of them could and the refusal that tells why none
    /// can (if a regiment that mans walls was refused). `None` unless
    /// regiments are selected over a building of yours.
    fn manning_under_cursor(&self) -> Option<(StructureHandle, usize, Option<Refusal>)> {
        if !self.conquest_match() || self.watching.is_some() || self.selected.regiments().is_empty()
        {
            return None;
        }
        let side = self.sandbox.side;
        let wall = self.building_under_cursor(|o| o == side)?;
        let (crew, why) = man_verdict(self.selected.regiments(), |h| self.world.man_check(h, wall));
        Some((wall, crew, why))
    }

    /// A right-click on a wall of yours: the selected regiments that can
    /// man it are sent up, and the rest do what the click means to them.
    /// Returns whether any regiment was sent.
    pub fn man_right_click(&mut self, at: Option<Vec2>) -> bool {
        if !self.conquest_match() || self.watching.is_some() || self.selected.regiments().is_empty()
        {
            return false;
        }
        let side = self.sandbox.side;
        let Some(wall) = self.building_under_cursor(|o| o == side) else {
            return false;
        };
        // A plain right-click on a gate marches through it; Alt mans it.
        if self.is_gate_piece(wall) && !self.input.alt {
            return false;
        }
        let (up, rest): (Vec<_>, Vec<_>) = (self.selected.regiments().iter())
            .partition(|&&h| self.world.man_check(h, wall).is_ok());
        if up.is_empty() {
            return false;
        }
        self.orders(up.into_iter().map(|regiment| Command::ManWall {
            regiment,
            structure: wall,
        }));
        // The rest get what the click means to them (workers mend or build
        // the wall), else a move. Those orders go to the selection, so it
        // is the rest for them.
        if let Some(at) = at.filter(|_| !rest.is_empty()) {
            let selected = std::mem::replace(&mut self.selected, Picked::from(rest));
            if !self.conquest_right_click(at) {
                self.issue_group_order(crate::hud::move_order(at));
            }
            self.selected = selected;
        }
        true
    }

    /// The line under the cursor over a wall of yours with regiments
    /// selected: that they can man it, or why they can't.
    pub fn man_hint(&self) -> Option<String> {
        let (wall, crew, why) = self.manning_under_cursor()?;
        let gate = self.is_gate_piece(wall);
        if gate && !self.input.alt {
            // A click marches through; say how to man it only if they could.
            return (crew > 0).then(|| "Alt+right-click to man the gatehouse".into());
        }
        if crew > 0 {
            Some(
                if gate {
                    "Right-click to man the gatehouse"
                } else {
                    "Right-click to man the wall"
                }
                .into(),
            )
        } else {
            why.map(|r| buildings::why(r).into())
        }
    }

    /// Whether `h` is a gate or gatehouse.
    fn is_gate_piece(&self, h: StructureHandle) -> bool {
        (self.world.structures())
            .and_then(|all| all.get(h))
            .is_some_and(|s| self.buildings.is_gate(s.building))
    }

    /// The raised wall of an enemy under the mouse that some of the
    /// selection could climb, with how many could and the refusal that
    /// tells why none can. `None` unless regiments are selected over a
    /// building of a side hostile to yours.
    fn climbing_under_cursor(&self) -> Option<(StructureHandle, usize, Option<Refusal>)> {
        let wall = self.enemy_wall_under_cursor()?;
        let (climbers, why) = man_verdict(self.selected.regiments(), |h| {
            self.world.climb_check(h, wall)
        });
        Some((wall, climbers, why))
    }

    /// The enemy building under the cursor, with regiments selected, in a
    /// Conquest match you play in.
    fn enemy_wall_under_cursor(&self) -> Option<StructureHandle> {
        if !self.conquest_match() || self.watching.is_some() || self.selected.regiments().is_empty()
        {
            return None;
        }
        let side = self.sandbox.side;
        self.building_under_cursor(|o| self.world.hostile(side, o))
    }

    /// A right-click on a raised wall of an enemy storms it: the selected
    /// foot go up ladders side by side along it, not in a queue at one spot
    /// (up to two over each siege tower docked at it), archers with them
    /// shoot whoever holds it, and the rest lay siege to it.
    /// Ctrl+right-click sends all of them to siege instead (returns false,
    /// leaving that to the usual right-click). Returns whether any
    /// regiment was sent up.
    pub fn climb_right_click(&mut self) -> bool {
        if self.input.command {
            return false;
        }
        let Some(wall) = self.enemy_wall_under_cursor() else {
            return false;
        };
        // One that is gone without the viewer knowing has no pieces to share
        // out: they all go for it, as at a wall they can't climb.
        if self.unaware_of(wall) {
            return false;
        }
        let (up, rest): (Vec<_>, Vec<_>) = (self.selected.regiments().iter())
            .partition(|&&h| self.world.climb_check(h, wall).is_ok());
        if up.is_empty() {
            return false;
        }
        let orders = self.storm(up, wall);
        self.orders(orders);
        if !rest.is_empty() {
            let selected = std::mem::replace(&mut self.selected, Picked::from(rest));
            self.issue_siege(wall);
            self.selected = selected;
        }
        true
    }

    /// What each of `up`, who can all climb the enemy's `wall`, does in a
    /// storm of it (see [`Self::climb_right_click`]).
    fn storm(&self, up: Vec<RegimentHandle>, wall: StructureHandle) -> Vec<Command> {
        let regiments = &self.world.regiments;
        let views: Vec<_> = up.iter().filter_map(|&h| regiments.get(h)).collect();
        let stats = |r: &gc_sim::RegimentView| &self.world.units()[usize::from(r.unit)];
        let (towers, men): (Vec<_>, Vec<_>) =
            (views.into_iter()).partition(|r| stats(r).has(gc_sim::tricks::ENGINE));
        let (archers, foot): (Vec<_>, Vec<_>) =
            (men.into_iter()).partition(|r| stats(r).range > gc_fixed::Fx::ZERO);
        let Some(all) = self.world.structures() else {
            return Vec::new();
        };
        let Some(struck) = all.get(wall) else {
            return Vec::new();
        };
        let at = |s: &StructureView| buildings::centre_of(s.tile, s.width, s.depth);
        let middle = at(&struck);
        let side = self.sandbox.side;
        // The wall it is a piece of, not another beyond it: out from there.
        let wall_of = self.world.walkway_from(wall);
        let near = |h: &StructureHandle| {
            let p = at(&all.get(*h)?);
            (p.distance(middle) < STORM_TILES).then_some((*h, p))
        };
        let pieces: Vec<_> = wall_of.iter().filter_map(near).collect();
        let on_it = |h: &StructureHandle| pieces.iter().any(|p| p.0 == *h);
        // The enemies up there, near enough to be the ones holding it.
        let holders: Vec<_> = (regiments.iter())
            .filter(|r| self.world.hostile(side, r.owner) && self.world.sees(side, r.handle))
            .filter(|r| self.world.wall_tiles(r.handle).iter().any(on_it))
            .map(|r| (r.handle, from_fx_vec(r.position)))
            .collect();
        // A siege tower docked at it already stays there, and has room for
        // some to go over it.
        let docked = |r: RegimentHandle| {
            let (tile, there) = self.world.dock_of(r)?;
            (there && on_it(&tile)).then_some(tile)
        };
        let cover = !foot.is_empty() && !holders.is_empty();
        let (shoot, climb) = if cover {
            (archers, foot)
        } else {
            (Vec::new(), foot.into_iter().chain(archers).collect())
        };
        let pushed: Vec<_> = (towers.iter())
            .filter(|r| docked(r.handle).is_none())
            .collect();
        let mut orders: Vec<Command> = (pushed.iter())
            .map(|r| Command::Climb {
                regiment: r.handle,
                structure: wall,
            })
            .collect();
        orders.extend(shoot.iter().filter_map(|r| {
            let p = from_fx_vec(r.position);
            let nearest = (holders.iter())
                .min_by(|a, b| p.distance_squared(a.1).total_cmp(&p.distance_squared(b.1)))?;
            Some(Command::Attack {
                regiment: r.handle,
                target: nearest.0,
            })
        }));
        if let Some(first) = climb.first() {
            let pieces: Vec<_> = (pieces.iter().copied())
                .filter(|p| self.world.climb_check(first.handle, p.0).is_ok())
                .collect();
            let men: Vec<_> = (climb.iter())
                .map(|r| (r.handle, from_fx_vec(r.position)))
                .collect();
            let mut over = Vec::new();
            for r in regiments.iter().filter(|r| r.owner == side) {
                let Some(spot) = docked(r.handle).and_then(|t| near(&t)) else {
                    continue;
                };
                over.push((spot, self.world.dock_room(r.handle)));
            }
            // One pushed up now has its spot kept for it.
            over.extend(pushed.first().map(|_| ((wall, middle), 0)));
            orders.extend(
                (ladders((wall, middle), &pieces, &men, &over).into_iter()).map(
                    |(regiment, structure)| Command::Climb {
                        regiment,
                        structure,
                    },
                ),
            );
        }
        orders
    }

    /// The line under the cursor over an enemy wall with regiments
    /// selected: that they can climb it, or why they can't.
    pub fn climb_hint(&self) -> Option<String> {
        let (_, climbers, why) = self.climbing_under_cursor()?;
        if self.input.command {
            return Some("Right-click to attack the wall".into());
        }
        if climbers > 0 {
            return Some("Right-click to storm the wall on ladders (Ctrl: attack it)".into());
        }
        Some(
            match why? {
                Refusal::NoWalkway => {
                    "Only a raised wall (level 2 or 3) or a gatehouse can be climbed."
                }
                Refusal::Busy => "They can't climb now: it isn't finished, or they are fighting.",
                Refusal::Unpowered => "That wall stands open without its power.",
                Refusal::Unknown => "Only foot and archers can climb walls.",
                r => buildings::why(r),
            }
            .into(),
        )
    }

    /// A right-click in Conquest that means more than a move: the rally
    /// point of a selected building that trains, or workers (and only
    /// workers) sent to a seep, a vein or one of your buildings. Returns
    /// whether it was one.
    pub fn conquest_right_click(&mut self, at: Vec2) -> bool {
        if !self.conquest_match() || self.watching.is_some() {
            return false;
        }
        if self.plan_right_click() {
            return true;
        }
        if self.picked_structure().is_some() {
            let rallying: Vec<StructureHandle> = (self.selected.structures().iter().copied())
                .filter(|&h| {
                    let s = self.world.structures().and_then(|s| s.get(h));
                    s.is_some_and(|s| self.trains(s.building).next().is_some())
                })
                .collect();
            if !rallying.is_empty() {
                self.orders((rallying.into_iter()).map(|structure| Command::Rally {
                    structure,
                    at: fx_vec(at),
                }));
            }
            return true;
        }
        if self.send_trading(at) {
            return true;
        }
        // A mixed selection moves together, and an enemy there is attacked.
        let (regiments, units) = (&self.world.regiments, &self.data.conquest_units);
        if !self.selection_all_workers() || self.enemy_at(at).is_some() {
            return false;
        }
        let side = self.sandbox.side;
        // Workers used up by what they build (the Brood's) can only start a
        // foundation nothing has started, and one is enough.
        let spent = (self.selected.regiments().iter())
            .any(|&h| has_flag(regiments, units, h, UNIT_CONSUMED));
        // A broken dam's standing tiles take a worker to mend the gap, even
        // one of the Brood's, which a dam doesn't use up.
        let broken = self.broken_under_cursor();
        if let Some((structure, None)) = broken {
            self.orders(
                (self.selected.regiments().to_vec().into_iter()).map(|regiment| {
                    Command::Construct {
                        regiment,
                        structure,
                    }
                }),
            );
            self.tell("Mend the dam".into());
            return true;
        }
        let mend = self.building_under_cursor(|o| o == side).filter(|&h| {
            self.world
                .structures()
                .and_then(|s| s.get(h))
                .is_some_and(|s| {
                    if spent {
                        !s.finished() && !s.growing
                    } else {
                        needs_hands(s)
                    }
                })
        });
        enum Job {
            Mend(StructureHandle),
            Gather(u16),
        }
        // Workers that can't gather there (the Choir's only build; the
        // Concord's have nowhere to take Grub) just walk to the node, with
        // any others, who gather.
        let gathers =
            |node| (self.selected.regiments().iter()).any(|&h| self.world.can_gather(h, node));
        let job = match (mend, self.node_near(at).filter(|&n| gathers(n))) {
            (Some(structure), _) => Job::Mend(structure),
            (None, Some(node)) => Job::Gather(node),
            (None, None) => {
                // Say why the dam under the cursor can't be mended.
                let Some((_, Some(why))) = broken else {
                    return false;
                };
                self.refuse(mend_why(why).into());
                return true;
            }
        };
        let work = |regiment| match job {
            Job::Mend(structure) => Command::Construct {
                regiment,
                structure,
            },
            Job::Gather(node) if !self.world.can_gather(regiment, node) => Command::MoveTo {
                regiment,
                target: crate::fx_vec(at),
                facing: None,
                files: 0,
                pace: gc_fixed::Fx::ZERO,
                brigade: 0,
            },
            Job::Gather(node) => Command::Gather { regiment, node },
        };
        let crew = match job {
            Job::Mend(_) if spent => 1,
            _ => self.selected.regiments().len(),
        };
        self.human_orders.extend(
            self.selected
                .regiments()
                .iter()
                .take(crew)
                .map(|&regiment| PlayerCommand {
                    player: side,
                    command: work(regiment),
                }),
        );
        self.ui_sound(sounds::UiSound::Move);
        true
    }

    /// A right-click on a tile your side has planned: with Ctrl (or Cmd)
    /// it drops the whole planned line that tile is on; otherwise, if the
    /// selection is all workers, they go to work the plans. Whether it was
    /// one.
    fn plan_right_click(&mut self) -> bool {
        let Some(line) = self.plan_under_cursor() else {
            return false;
        };
        if self.input.command {
            let [x0, y0, x1, y1] = line;
            self.order(Command::DropPlan {
                from: (x0, y0),
                to: (x1, y1),
            });
            self.tell("Dropped the planned wall.".into());
            return true;
        }
        if !self.selection_all_workers() {
            return false;
        }
        self.work_plans();
        true
    }

    /// Caravans among the selection go to trade at the post at `at`: a
    /// building under the mouse that is one for them (their own Waystation,
    /// an ally's main building) or a neutral post by it. Whether it did.
    fn send_trading(&mut self, at: Vec2) -> bool {
        let traders: Vec<RegimentHandle> = (self.selected.regiments().iter().copied())
            .filter(|&h| self.world.trades(h))
            .collect();
        if traders.is_empty() || self.enemy_at(at).is_some() {
            return false;
        }
        let side = self.sandbox.side;
        let world = &self.world;
        let building = self
            .building_under_cursor(|_| true)
            .map(TradePost::Structure);
        let hamlet = || {
            world
                .trade_posts()
                .iter()
                .enumerate()
                .map(|(i, p)| (i as u16, from_fx_vec(*p).distance(at)))
                .filter(|&(_, d)| d <= POST_REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| TradePost::Hamlet(i))
        };
        let Some(post) = building
            .filter(|&p| world.is_trade_post(side, p))
            .or_else(hamlet)
            .filter(|&p| world.is_trade_post(side, p))
        else {
            return false;
        };
        self.orders(
            traders
                .into_iter()
                .map(|regiment| Command::Trade { regiment, post }),
        );
        true
    }

    /// The seep or vein nearest `at`, if one is within reach.
    fn node_near(&self, at: Vec2) -> Option<u16> {
        self.world
            .economy()?
            .nodes()
            .map(|n| (n.index, from_fx_vec(n.at).distance(at)))
            .filter(|&(_, d)| d <= NODE_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// Give `command` as the side you command.
    fn order(&mut self, command: Command) {
        self.orders([command]);
    }

    /// Give `commands` as the side you command, all in the same tick.
    pub(crate) fn orders(&mut self, commands: impl IntoIterator<Item = Command>) {
        let player = self.sandbox.side;
        (self.human_orders).extend(
            commands
                .into_iter()
                .map(|command| PlayerCommand { player, command }),
        );
        self.ui_sound(sounds::UiSound::Move);
    }
}

/// Whether regiment `h` is a worker.
pub(crate) fn is_worker(
    regiments: &Regiments,
    units: &[ConquestUnitRecord],
    h: RegimentHandle,
) -> bool {
    regiments.get(h).is_some_and(|r| {
        units
            .get(usize::from(r.unit))
            .is_some_and(ConquestUnitRecord::worker)
    })
}

/// Whether regiment `h`'s unit has the `UNIT_*` flag `flag`.
fn has_flag(
    regiments: &Regiments,
    units: &[ConquestUnitRecord],
    h: RegimentHandle,
    flag: u16,
) -> bool {
    regiments.get(h).is_some_and(|r| {
        units
            .get(usize::from(r.unit))
            .is_some_and(|u| u.flags & flag != 0)
    })
}

/// A gate mode's name on the card.
pub fn gate_name(mode: GateMode) -> &'static str {
    match mode {
        GateMode::Auto => "Auto",
        GateMode::Locked => "Locked",
        GateMode::Open => "Open",
    }
}

/// What a gate's mode means, for its card and tooltips.
pub fn gate_line(mode: GateMode) -> &'static str {
    match mode {
        GateMode::Auto => "Gate: Auto - opens for your side as they march up",
        GateMode::Locked => "Gate: Locked - shut to everyone",
        GateMode::Open => "Gate: Open - anyone can pass",
    }
}

/// The units that evolve from `from`, in table order.
fn evolutions_of(units: &[ConquestUnitRecord], from: UnitId) -> impl Iterator<Item = UnitId> + '_ {
    (units.iter().enumerate())
        .filter(move |(_, u)| u.evolves_from == from)
        .map(|(i, _)| i as UnitId)
}

/// The card's slots for a regiment's evolutions: one each, as many as
/// there is room for.
fn evolve_slots(evolutions: impl Iterator<Item = UnitId>) -> [Option<Action>; GRID_SLOTS] {
    let mut slots = [None; GRID_SLOTS];
    for (slot, into) in EVOLVE_SLOTS.into_iter().zip(evolutions) {
        slots[slot] = Some(Action::Evolve(into));
    }
    slots
}

/// Why a button can't be had, as [`GridSlot`](gc_ui::hud::GridSlot) shows it.
#[derive(Clone, Debug, Default)]
pub struct Held {
    pub short: [bool; 2],
    pub lock: Option<u8>,
    pub why: String,
}

/// "You have 95 of 150 Grub", for whichever of `cost` (Grub, Marrow) is
/// more than `have`; `None` when both can be paid.
pub(crate) fn short_words(have: [u32; 2], cost: [u32; 2]) -> Option<String> {
    let parts: Vec<String> = (["Grub", "Marrow"].iter().enumerate())
        .filter(|&(k, _)| have[k] < cost[k])
        .map(|(k, name)| format!("{} of {} {name}", have[k], cost[k]))
        .collect();
    (!parts.is_empty()).then(|| format!("You have {}", parts.join(" and ")))
}

/// Write a grid slot's price: Grub, and Marrow after a slash if it costs
/// any. Answers the two.
fn price(detail: &mut String, grub: impl Into<u32>, marrow: impl Into<u32>) -> [u32; 2] {
    let (grub, marrow) = (grub.into(), marrow.into());
    let _ = match marrow {
        0 => write!(detail, "{grub}"),
        m => write!(detail, "{grub}/{m}"),
    };
    [grub, marrow]
}

/// A building still going up, or damaged: workers have work there.
fn needs_hands(s: StructureView) -> bool {
    !s.finished() || s.hp < s.max_hp
}

/// The card of a selected building. `gate`: it is a gate of yours, which
/// takes its mode in the first slots (Q, W, E), going up or standing, and
/// keeps its upgrade (to a gatehouse) in the last. `own_wall`: a drawn wall
/// of yours, whose tiles are raised a stretch at a time, not upgraded one by
/// one (a top-level wall has nothing to offer). `state`: whether it is
/// finished and whether its upgrade is going up. `next`: what it upgrades to.
fn building_slots(
    gate: bool,
    own_wall: bool,
    (finished, upgrading): (bool, bool),
    next: Option<BuildingId>,
    trains: impl Iterator<Item = UnitId>,
) -> [Option<Action>; GRID_SLOTS] {
    let mut slots = [None; GRID_SLOTS];
    if gate {
        for (slot, mode) in slots.iter_mut().zip(GateMode::ALL) {
            *slot = Some(Action::SetGate(mode));
        }
    }
    if own_wall && finished && !upgrading {
        slots[SLOT_LAST] = next.map(Action::RaiseWall);
    } else if !finished || (own_wall && upgrading) {
        slots[SLOT_LAST] = Some(Action::CallOff);
    } else {
        // It still trains while it upgrades.
        for (slot, u) in slots[..SLOT_LAST].iter_mut().zip(trains) {
            *slot = Some(Action::Train(u));
        }
        slots[SLOT_LAST] = if upgrading {
            Some(Action::CallOff)
        } else {
            next.map(Action::Upgrade)
        };
    }
    slots
}

/// Put a button for each of `studies` into the free slots before the last,
/// in order; and while the building `studying` one (with no upgrade going
/// up), Call off into the last.
fn add_studies(
    slots: &mut [Option<Action>; GRID_SLOTS],
    studies: impl Iterator<Item = u8>,
    studying: bool,
) {
    let free = slots[..SLOT_LAST].iter_mut().filter(|s| s.is_none());
    for (slot, item) in free.zip(studies) {
        *slot = Some(Action::Research(item));
    }
    if studying {
        slots[SLOT_LAST] = Some(Action::CallOff);
    }
}

/// Why a study can't begin, in the panel's words.
fn study_why(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Busy => "One study at a time here, and one of a line at once.",
        Refusal::Unpowered => "It has no power: studies wait for a field of power.",
        r => buildings::why(r),
    }
}

/// A research building nothing comes of: it unlocks no unit (the Brood's
/// Chrysalis Chamber does), and the match's table (`studies`) has nothing
/// for it, as in a recording made without research. The build menu greys
/// it, so nobody pays for one; a Siege's town plans still place theirs.
fn nothing_to_research(
    table: &buildings::Table,
    units: &[ConquestUnitRecord],
    studies: &[gc_sim::research::ResearchStats],
    building: BuildingId,
) -> bool {
    let tech = (table.stats.get(usize::from(building)))
        .is_some_and(|s| s.role == gc_sim::structures::Role::Tech);
    tech && units.iter().all(|u| u.unlocked_at != building)
        && studies.iter().all(|r| r.building != building)
}

/// The build menu on the grid: the buildings in order, one to a slot. With
/// more than the grid has slots, the last slot flips between two pages
/// (`second` says which is showing).
fn menu_page(
    menu: impl Iterator<Item = BuildingId> + Clone,
    second: bool,
) -> [Option<Action>; GRID_SLOTS] {
    let mut slots = [None; GRID_SLOTS];
    let more = menu.clone().count() > GRID_SLOTS;
    let (per_page, skip) = match (more, second) {
        (false, _) => (GRID_SLOTS, 0),
        (true, false) => (SLOT_LAST, 0),
        (true, true) => (SLOT_LAST, SLOT_LAST),
    };
    for (slot, b) in slots.iter_mut().zip(menu.skip(skip).take(per_page)) {
        *slot = Some(Action::Lay(b));
    }
    if more {
        slots[SLOT_LAST] = Some(Action::MoreBuildings);
    }
    slots
}

/// Why a broken dam can't be mended, in the panel's words.
fn mend_why(why: Refusal) -> &'static str {
    match why {
        // The tiles that fell are not rough: something stands there now.
        Refusal::Rough => "Something stands in the gap.",
        other => buildings::why(other),
    }
}

/// How far along a wall from the piece clicked a storm spreads, in tiles.
const STORM_TILES: f32 = 24.0;
/// How far apart along a wall regiments put up their ladders, in tiles.
const LADDERS_APART: f32 = 5.0;

/// Where each of `men` (with where they stand) climbs a wall: first `over`
/// the siege towers at it (each tower's piece and how many it has room
/// for), then one each at the piece `clicked` and at the others of `pieces`
/// (the wall's, nearest along it first), all [`LADDERS_APART`]. Each spot
/// takes whoever is nearest it; with more regiments than spots, they go up
/// behind others.
fn ladders<R: Copy, S: Copy>(
    clicked: (S, Vec2),
    pieces: &[(S, Vec2)],
    men: &[(R, Vec2)],
    over: &[((S, Vec2), u8)],
) -> Vec<(R, S)> {
    let mut spots: Vec<(S, Vec2)> = Vec::new();
    for &p in std::iter::once(&clicked).chain(pieces) {
        let taken = over.iter().map(|o| &o.0).chain(&spots);
        if taken
            .into_iter()
            .all(|s| s.1.distance(p.1) >= LADDERS_APART)
        {
            spots.push(p);
        }
    }
    if spots.is_empty() {
        spots.push(clicked);
    }
    let mut left = men.to_vec();
    let order = (over.iter())
        .flat_map(|&(spot, room)| std::iter::repeat_n(spot, room.into()))
        .chain(spots.iter().copied().cycle());
    let mut out = Vec::with_capacity(men.len());
    for spot in order.take(men.len()) {
        let to = |m: &(R, Vec2)| m.1.distance_squared(spot.1);
        let next = (0..left.len()).min_by(|&a, &b| to(&left[a]).total_cmp(&to(&left[b])));
        if let Some(k) = next {
            out.push((left.swap_remove(k).0, spot.0));
        }
    }
    out
}

/// Of the `selected` regiments, how many `check` lets man a wall, and
/// if none can, why: the first refusal given by a regiment that can man
/// walls at all (`Refusal::Unknown` means it can't, or not that wall).
fn man_verdict<T: Copy>(
    selected: &[T],
    check: impl Fn(T) -> Result<(), Refusal>,
) -> (usize, Option<Refusal>) {
    let mut crew = 0;
    let mut why = None;
    for &h in selected {
        match check(h) {
            Ok(()) => crew += 1,
            Err(Refusal::Unknown) => {}
            Err(r) => why = why.or(Some(r)),
        }
    }
    (crew, why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_storm_puts_its_ladders_side_by_side() {
        let wall: Vec<_> = (0..40).map(|x| (x, Vec2::new(x as f32, 10.0))).collect();
        // Out from the piece clicked, as they join.
        let mut along = wall.clone();
        along.sort_by_key(|p| (p.0 - 20i32).abs());
        let men: Vec<_> = (0..4)
            .map(|k| (k, Vec2::new(10.0 + 6.0 * k as f32, 0.0)))
            .collect();
        let mut up = ladders(wall[20], &along, &men, &[]);
        up.sort_unstable();
        let spots: Vec<i32> = up.iter().map(|u| u.1).collect();
        for (k, a) in spots.iter().enumerate() {
            assert!(
                spots[k + 1..].iter().all(|b| (*a - *b).abs() >= 5),
                "{spots:?}"
            );
        }
        assert!(spots.contains(&20));
        // Two over a tower docked beside the piece clicked, the rest on
        // ladders clear of it.
        let up = ladders(wall[20], &along, &men, &[(wall[22], 2)]);
        assert_eq!(up.iter().filter(|u| u.1 == 22).count(), 2);
        assert!(up.iter().all(|u| u.1 == 22 || (u.1 - 22).abs() >= 5));
        // One still on its way has its spot kept.
        let up = ladders(wall[20], &along, &men, &[(wall[20], 0)]);
        assert!(up.iter().all(|u| (u.1 - 20).abs() >= 5));
        // A wall one piece long: they go up one behind another.
        assert_eq!(ladders(wall[0], &wall[..1], &men, &[]).len(), 4);
    }

    #[test]
    fn manning_goes_to_those_who_can_and_names_the_refusal() {
        // Regiments 0 and 1 can man; 2 can't man walls at all; 3 is told
        // to raise the wall first.
        let check = |h: u8| match h {
            0 | 1 => Ok(()),
            2 => Err(Refusal::Unknown),
            _ => Err(Refusal::NoWalkway),
        };
        assert_eq!(
            man_verdict(&[0, 2, 3], check),
            (1, Some(Refusal::NoWalkway))
        );
        assert_eq!(man_verdict(&[0, 1], check), (2, None));
        assert_eq!(man_verdict(&[2], check), (0, None));
        assert_eq!(man_verdict(&[2, 3], check), (0, Some(Refusal::NoWalkway)));
        assert_eq!(man_verdict::<u8>(&[], check), (0, None));
    }

    #[test]
    fn only_a_wall_with_a_next_level_can_be_raised() {
        let data = crate::data::load();
        let table = crate::buildings::Table::new(&data);
        let id = |name: &str| {
            data.buildings
                .iter()
                .position(|b| b.name() == name)
                .unwrap_or_else(|| panic!("no {name}")) as BuildingId
        };
        // The card offers Raise on a wall that has a next level; the top
        // level and a plain building have none.
        let has_next_level = |name: &str| {
            let b = id(name);
            table.is_wall(b) && upgrade_of(&table, b).is_some()
        };
        assert!(has_next_level("Palisade") && has_next_level("Stone Wall"));
        assert!(!has_next_level("Castle Wall") && !has_next_level("Clan Hall"));
        assert_eq!(upgrade_of(&table, id("Palisade")), Some(id("Stone Wall")));
        assert!(!table.is_wall(id("Clan Hall")));
    }

    /// The building type that upgrades `b`.
    fn upgrade_of(table: &crate::buildings::Table, b: BuildingId) -> Option<BuildingId> {
        (0..table.len() as BuildingId)
            .find(|&n| table.stats[usize::from(n)].upgrades_from == Some(b))
    }

    #[test]
    fn a_finished_gate_offers_its_gatehouse_after_its_modes() {
        let data = crate::data::load();
        let table = crate::buildings::Table::new(&data);
        let mut seen = 0;
        for b in 0..table.len() as BuildingId {
            if !table.is_gate(b) || table.is_gatehouse(b) {
                continue;
            }
            seen += 1;
            let up = upgrade_of(&table, b).expect("a gate has a gatehouse");
            assert!(table.is_gatehouse(up), "{}", table.name(up));
            let card = |state, next| building_slots(true, false, state, next, std::iter::empty());
            let slots = card((true, false), Some(up));
            for (slot, mode) in slots.iter().zip(GateMode::ALL) {
                assert_eq!(*slot, Some(Action::SetGate(mode)));
            }
            assert_eq!(slots[SLOT_LAST], Some(Action::Upgrade(up)));
            // It goes up on its own: calling it off, the modes kept.
            let going = card((true, true), Some(up));
            assert_eq!(going[SLOT_LAST], Some(Action::CallOff));
            assert_eq!(going[0], Some(Action::SetGate(GateMode::ALL[0])));
            // The gatehouse itself has nothing more to offer.
            assert_eq!(card((true, false), upgrade_of(&table, up))[SLOT_LAST], None);
        }
        assert_eq!(
            seen, 3,
            "a gate each for the Clans, the Concord and the Brood"
        );
        assert!(GateMode::ALL.len() < SLOT_LAST);
    }

    #[test]
    fn a_long_build_menu_takes_two_pages_and_shows_every_building_once() {
        let slots = |n: BuildingId, second| menu_page(0..n, second);
        // Twelve fit; no page button.
        let all = slots(12, false);
        assert!(all.iter().all(|s| matches!(s, Some(Action::Lay(_)))));
        // Thirteen: eleven, the button; then the other two, the button.
        let (first, second) = (slots(13, false), slots(13, true));
        assert_eq!(first[SLOT_LAST], Some(Action::MoreBuildings));
        assert_eq!(second[SLOT_LAST], Some(Action::MoreBuildings));
        let laid = |page: &[Option<Action>; GRID_SLOTS]| -> Vec<BuildingId> {
            page.iter()
                .filter_map(|s| match s {
                    Some(Action::Lay(b)) => Some(*b),
                    _ => None,
                })
                .collect()
        };
        let both: Vec<BuildingId> = [laid(&first), laid(&second)].concat();
        assert_eq!(both, (0..13).collect::<Vec<_>>());
    }

    #[test]
    fn the_build_menu_lists_no_gatehouse_but_every_gate() {
        let data = crate::data::load();
        let table = crate::buildings::Table::new(&data);
        for f in gc_data::Faction::ALL {
            let menu: Vec<BuildingId> = table.buildable(f).collect();
            assert!(menu.iter().all(|&b| !table.is_gatehouse(b)));
            let gates = menu.iter().filter(|&&b| table.is_gate(b)).count();
            assert_eq!(gates, usize::from(f != gc_data::Faction::Choir), "{f:?}");
        }
    }

    #[test]
    fn a_research_building_is_greyed_only_where_the_match_has_no_studies() {
        let data = crate::data::load();
        let table = crate::buildings::Table::new(&data);
        let studies: Vec<_> = data
            .research
            .iter()
            .map(crate::conquest::study_of)
            .collect();
        let idle = |studies: &[gc_sim::research::ResearchStats]| -> Vec<&str> {
            gc_data::Faction::ALL
                .into_iter()
                .flat_map(|f| table.buildable(f))
                .filter(|&b| nothing_to_research(&table, data.conquest_units, studies, b))
                .map(|b| table.name(b))
                .collect()
        };
        assert!(idle(&studies).is_empty());
        // An old recording: an empty table.
        assert_eq!(idle(&[]), ["Forge", "Harmonics Lab"]);
    }

    #[test]
    fn each_factions_studying_building_has_room_for_its_studies_and_trainees() {
        let data = crate::data::load();
        for f in gc_data::Faction::ALL {
            let studies: Vec<u8> = (data.research.iter().enumerate())
                .filter(|(_, r)| r.faction() == f)
                .map(|(i, _)| i as u8)
                .collect();
            let building = data.research[usize::from(studies[0])].building;
            // Three lines and two choices: what a side new to it is offered.
            let offered: Vec<u8> = (studies.iter().copied())
                .filter(|&i| data.research[usize::from(i)].level == 1)
                .collect();
            assert_eq!(offered.len(), 5, "{f:?}");
            let trainees: Vec<UnitId> = (0..data.conquest_units.len() as UnitId)
                .filter(|&u| data.conquest_units[usize::from(u)].trained_at == building)
                .collect();
            let n = trainees.len();
            let mut slots =
                building_slots(false, false, (true, false), None, trainees.iter().copied());
            add_studies(&mut slots, offered.iter().copied(), false);
            for (slot, &u) in slots.iter().zip(&trainees) {
                assert_eq!(*slot, Some(Action::Train(u)), "{f:?}");
            }
            for (slot, &i) in slots[n..].iter().zip(&offered) {
                assert_eq!(*slot, Some(Action::Research(i)), "{f:?}");
            }
            assert!(n + offered.len() <= SLOT_LAST, "{f:?}");
            assert_eq!(slots[SLOT_LAST], None, "{f:?}");
            // While it studies, the last slot calls it off.
            add_studies(&mut slots, std::iter::empty(), true);
            assert_eq!(slots[SLOT_LAST], Some(Action::CallOff), "{f:?}");
        }
    }

    #[test]
    fn a_building_with_no_studies_offers_none() {
        let mut slots = [None; GRID_SLOTS];
        add_studies(&mut slots, std::iter::empty(), false);
        assert!(slots.iter().all(Option::is_none));
    }

    #[test]
    fn a_wall_with_a_next_level_is_raised_not_upgraded() {
        let slots = building_slots(false, true, (true, false), Some(3), std::iter::empty());
        assert_eq!(slots[SLOT_LAST], Some(Action::RaiseWall(3)));
        let slots = building_slots(false, false, (true, false), Some(3), [4].into_iter());
        assert_eq!(slots[0], Some(Action::Train(4)));
        assert_eq!(slots[SLOT_LAST], Some(Action::Upgrade(3)));
        let unfinished = building_slots(false, false, (false, false), Some(3), [4].into_iter());
        assert_eq!(unfinished[SLOT_LAST], Some(Action::CallOff));
        assert_eq!(unfinished[0], None);
    }

    #[test]
    fn a_brood_regiment_is_offered_each_of_its_evolutions_over_the_battle_grid() {
        let data = crate::data::load();
        let units = &data.conquest_units;
        let evolving: Vec<UnitId> = (0..units.len() as UnitId)
            .filter(|&u| evolutions_of(units, u).next().is_some())
            .collect();
        // Skitterlings and Chitin Guard, two forms each.
        assert_eq!(evolving.len(), 2);
        for from in evolving {
            let forms: Vec<UnitId> = evolutions_of(units, from).collect();
            assert_eq!(forms.len(), 2);
            assert!(
                forms
                    .iter()
                    .all(|&u| units[usize::from(u)].evolves_from == from)
            );
            let slots = evolve_slots(evolutions_of(units, from));
            assert_eq!(slots[EVOLVE_SLOTS[0]], Some(Action::Evolve(forms[0])));
            assert_eq!(slots[EVOLVE_SLOTS[1]], Some(Action::Evolve(forms[1])));
            assert_eq!(slots.iter().flatten().count(), 2);
        }
        // A unit nothing evolves from has none, and a third form has no room.
        assert!(evolve_slots(std::iter::empty()).iter().all(Option::is_none));
        let crowded = evolve_slots([1, 2, 3].into_iter());
        assert_eq!(crowded.iter().flatten().count(), EVOLVE_SLOTS.len());
        assert!(
            EVOLVE_SLOTS
                .iter()
                .all(|&s| s < GRID_SLOTS && s != SLOT_LAST)
        );
    }
}
