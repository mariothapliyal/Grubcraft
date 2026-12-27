//! The sandbox's panel for placing regiments.

use gc_match::battle::party_name;
use gc_sim::PlayerId;
use gc_ui::Icon;
use gc_ui::placer::{PLACE_COUNTS, PlaceBar, PlaceLater, PlacePicker, PlaceRow, PlaceSide};

use crate::hud::words::{faction_dye, troop_icon};
use crate::{MatchKind, Running, UnitTable, roster, sounds};

/// What a Place panel body was built for: the tab, the faction, and which
/// regiment types are in play.
type PlaceKey = (usize, gc_ai::Faction, crate::Play);

/// The Place panel's tab-dependent words, built once and shared by frames.
pub(super) struct PlaceBody {
    key: PlaceKey,
    /// The stats of the troops in `ids` as the rows were built, to see a
    /// tuned one.
    stats: Vec<gc_sim::UnitStats>,
    /// The rows as indices into the table they belong to (the buildings' tab:
    /// into the buildings).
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

/// A chip for each faction.
fn faction_chips() -> Vec<(&'static str, [u8; 3])> {
    (gc_ai::Faction::ALL.iter())
        .map(|&f| (roster::short_name(f), faction_dye(f)))
        .collect()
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
pub(super) struct PlaceText {
    body: Option<std::rc::Rc<PlaceBody>>,
    sides: Vec<(String, [u8; 3])>,
    /// The computer's level where it plays a side.
    computer: Vec<Option<&'static str>>,
    /// The tabs on offer (none outside the sandbox), and which is showing.
    tabs: &'static [&'static str],
    tab: usize,
    chip: usize,
    current: usize,
    side: usize,
    bar: Option<PlaceBar>,
}

/// The Place panel's tabs.
const PLACE_TABS: [&str; 3] = ["Field types", "All factions", "Buildings"];
const ROSTER_TAB: usize = 1;
const BUILDING_TAB: usize = 2;

/// Why the roster's workers and caravan are greyed.
const PLACE_REASON_ROSTER: &str = "Not regiments to fight with: workers gather and build, a caravan hauls Grub. Both need Conquest's economy.";

/// [`PlaceText`] as the HUD borrows it.
pub(super) struct PlaceView<'a> {
    rows: Vec<PlaceRow<'a>>,
    sides: Vec<PlaceSide<'a>>,
    computer: &'a [Option<&'a str>],
    later: Vec<PlaceLater<'a>>,
    chips: Vec<PlaceSide<'a>>,
    tabs: &'a [&'a str],
    tab: usize,
    chip: usize,
    reason: &'a str,
    current: usize,
    side: usize,
    bar: Option<PlaceBar>,
}

impl PlaceText {
    pub(super) fn view(&self) -> PlaceView<'_> {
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
            computer: &self.computer,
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
            bar: self.bar,
        }
    }
}

impl PlaceView<'_> {
    pub(super) fn picker(&self, open: bool, placing: bool) -> PlacePicker<'_> {
        PlacePicker {
            open,
            placing,
            rows: &self.rows,
            current: self.current,
            sides: &self.sides,
            side: self.side,
            computer: self.computer,
            reason: self.reason,
            later: &self.later,
            tabs: self.tabs,
            tab: self.tab,
            chips: &self.chips,
            chip: self.chip,
            bar: self.bar,
            buildings: self.tab == BUILDING_TAB,
        }
    }
}

impl Running {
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

    /// The tab showing: 0 the Field types, 1 all factions, 2 buildings.
    fn place_tab(&self) -> usize {
        usize::from(self.hud.place_tab).min(PLACE_TABS.len() - 1)
    }

    /// The panel's Fight / Pause button.
    pub(super) fn fight_or_pause(&mut self) {
        if self.can_place() {
            self.paused = !self.paused;
            self.sandbox.dirty = true;
            self.ui_sound(sounds::UiSound::Select);
        }
    }

    /// Put `count` regiments down a click.
    pub(super) fn place_count(&mut self, count: usize) {
        if self.can_place() && PLACE_COUNTS.contains(&count) {
            self.sandbox.count = count;
            self.sandbox.dirty = true;
            self.ui_sound(sounds::UiSound::Select);
        }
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
        let tab = self.place_tab();
        let faction = if tab == 0 {
            gc_ai::Faction::ALL[0]
        } else {
            self.place_faction()
        };
        let key = (tab, faction, self.play);
        let mut cache = self.hud.place_body.borrow_mut();
        if let Some(body) = cache.as_ref() {
            let table = self.table(tab == ROSTER_TAB);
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
        let body = std::rc::Rc::new(match tab {
            ROSTER_TAB => self.roster_body(key, faction),
            BUILDING_TAB => self.building_body(key, faction),
            _ => self.field_body(key),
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
            chips: faction_chips(),
            reason: PLACE_REASON_ROSTER,
        }
    }

    /// `faction`'s buildings.
    fn building_body(&self, key: PlaceKey, faction: gc_ai::Faction) -> PlaceBody {
        let table = &self.buildings;
        let ids: Vec<usize> = (0..table.len())
            .filter(|&i| table.faction(i as gc_sim::BuildingId) == Some(faction))
            .collect();
        let rows = ids
            .iter()
            .map(|&i| {
                let s = &table.stats[i];
                (
                    table.name(i as gc_sim::BuildingId).to_string(),
                    format!("{}x{} tiles  {} hp", s.width, s.depth, s.hp),
                    faction.name(),
                    Icon::Hammer,
                )
            })
            .collect();
        PlaceBody {
            key,
            stats: Vec::new(),
            ids,
            rows,
            later: Vec::new(),
            chips: faction_chips(),
            reason: "",
        }
    }

    /// A tab of the Place panel: show that table's troops.
    pub(super) fn place_tab_to(&mut self, tab: usize) {
        if self.can_place() {
            self.hud.place_tab = tab.min(PLACE_TABS.len() - 1) as u8;
            self.sandbox.dirty = true;
            self.ui_sound(sounds::UiSound::Select);
        }
    }

    /// A faction chip of the roster tab.
    pub(super) fn place_faction_to(&mut self, i: usize) {
        if self.can_place() && i < gc_ai::Faction::ALL.len() {
            self.hud.place_faction = i as u8;
            self.sandbox.dirty = true;
            self.ui_sound(sounds::UiSound::Select);
        }
    }

    /// Start the sandbox again on the roster table (`roster`) or the Field
    /// types, with the same side to command and the computer still playing
    /// the sides it had. The field is cleared: the two
    /// tables number their troops differently, so one world cannot hold both.
    fn restart_sandbox(&mut self, roster: bool) {
        let (side, faction, yaw) = (self.sandbox.side, self.hud.place_faction, self.camera.yaw);
        let (count, paused) = (self.sandbox.count, self.paused);
        let computers: Vec<_> = (self.minds.iter())
            .map(|m| (m.party(), m.difficulty(), m.personality().name.clone()))
            .collect();
        self.start_match_now(MatchKind::Sandbox { roster });
        for (party, level, persona) in computers {
            self.seat_mind(party, level, gc_ai::personality::find(&persona));
        }
        self.sandbox.side = side;
        self.sandbox.count = count;
        self.paused = paused;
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
    pub(super) fn place_unit(&mut self, i: usize) {
        if !self.can_place() {
            return;
        }
        if self.place_tab() == BUILDING_TAB {
            if let Some(&building) = self.place_body().ids.get(i) {
                self.sandbox.building = building as gc_sim::BuildingId;
                self.sandbox.building_tool = true;
                self.sandbox.placing = false;
                self.hud.armed = None;
                self.sandbox.dirty = true;
                self.ui_sound(sounds::UiSound::Select);
            }
            return;
        }
        let want_roster = self.place_tab() == ROSTER_TAB;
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
    pub(super) fn place_hint(&self) -> Option<String> {
        if !self.can_place() || !(self.sandbox.placing || self.sandbox.building_tool) {
            return None;
        }
        let side = party_name(&self.parties, self.sandbox.side);
        Some(if self.sandbox.building_tool {
            format!(
                "Placing {} for {side} - click to place, R turns, right-click removes, K or Esc stops",
                self.buildings.name(self.sandbox.building)
            )
        } else {
            format!(
                "Placing {} for {side} - click to place, right-click removes, {{BuildMenu}} or Esc stops",
                self.units.names[self.sandbox.unit as usize]
            )
        })
    }

    /// The words of the Place panel, owned so the HUD can borrow them for a
    /// frame; `None` where the panel is not on offer.
    pub(super) fn place_text(&self) -> Option<PlaceText> {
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
        let computer = (0..self.parties.len() as PlayerId)
            .map(|side| self.minds.get(side).map(|m| m.difficulty().name()))
            .collect();
        // The row of what is being placed, if this tab's table has it.
        let chosen = if tab == BUILDING_TAB {
            (self.sandbox.building_tool).then_some(usize::from(self.sandbox.building))
        } else {
            // Whether the table showing is the one the sandbox runs on.
            ((tab == ROSTER_TAB) == self.play.roster_table()).then_some(self.sandbox.unit as usize)
        };
        let current = chosen
            .and_then(|id| body.ids.iter().position(|&i| i == id))
            .unwrap_or(usize::MAX);
        Some(PlaceText {
            body: Some(body),
            sides,
            computer,
            tabs: &PLACE_TABS,
            tab,
            chip: usize::from(self.hud.place_faction),
            current,
            side: self.sandbox.side as usize,
            bar: Some(PlaceBar {
                paused: self.paused,
                count: self.sandbox.count,
            }),
        })
    }
}
