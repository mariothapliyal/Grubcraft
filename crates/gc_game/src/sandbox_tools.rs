//! The sandbox's tools and the developer's keys: sides, placing regiments
//! and buildings, removing them, and tuning unit stats and lights.

use gc_ai::{Difficulty, Mind, MindConfig};
use gc_match::battle::party_name;
use gc_platform::tagged_alloc::Tag;
use gc_platform::{logln, tagged_alloc};
use gc_render::BoxInstance;
use gc_sim::{
    BuildingId, BuildingStats, Formation, PlayerCommand, PlayerId, RegimentHandle, StructureHandle,
    UnitId, UnitStats,
};
use glam::Vec2;
use winit::keyboard::KeyCode;

use crate::convert::{from_fx_vec, fx_to_f32, fx_vec};
use crate::match_setup::Play;
use crate::{
    BLOCKED_COLOR, PLATE_HEIGHT, Running, SandboxPage, atmosphere, buildings, color_of, hud,
    roster, sandbox, sounds,
};

/// Whether `code` is one of the sandbox's tools or a developer's key that
/// [`sandbox_tools_on`] rules on. The credits (C), Shift+V and Shift+H share
/// their keys with battle orders, so they ask it where they are handled.
pub(crate) fn sandbox_tool(code: KeyCode, shift: bool, conquest: bool) -> bool {
    match code {
        KeyCode::KeyI
        | KeyCode::KeyK
        | KeyCode::Quote
        | KeyCode::KeyL
        | KeyCode::Backslash
        | KeyCode::Delete
        | KeyCode::Backspace
        | KeyCode::BracketLeft
        | KeyCode::BracketRight
        | KeyCode::F9
        | KeyCode::F10
        | KeyCode::F12 => true,
        // In Conquest B opens the workers' build menu instead.
        KeyCode::KeyB => !conquest,
        // Shift+R reloads the data; plain R is the grid's Formation.
        KeyCode::KeyR => shift,
        _ => false,
    }
}

/// Whether the sandbox's tools and the developer's keys work: in the sandbox
/// (and the drill) and while watching a replay, never in a match against the
/// computer or over the network. There they would show the enemy's side and
/// plans, or put troops down from nowhere.
fn sandbox_tools_on(online: bool, watching: bool, conquest: bool, battle: bool) -> bool {
    !online && (watching || !(conquest || battle))
}

impl Running {
    /// Whether the sandbox's tools work here (see [`sandbox_tools_on`]).
    pub(crate) fn sandbox_tools(&self) -> bool {
        sandbox_tools_on(
            self.online.is_some(),
            self.watching.is_some(),
            self.conquest_match(),
            self.battle.is_some(),
        )
    }

    /// Stop or start the clock. Starting it puts the placing tools away, so
    /// that clicks select and order again.
    pub(crate) fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if !paused {
            self.sandbox.placing = false;
            self.sandbox.building_tool = false;
        }
        self.sandbox.dirty = true;
    }

    /// Tab: command the next side. The selection belongs to the old side,
    /// so it is dropped; with the drill running, it leaves the new side alone.
    pub(crate) fn switch_side(&mut self) {
        let sides = self.parties.len().max(1) as PlayerId;
        self.set_side((self.sandbox.side + 1) % sides);
    }

    /// Command (and place for) `side`, if the sandbox has it.
    pub(crate) fn set_side(&mut self, side: PlayerId) {
        if usize::from(side) >= self.parties.len().max(1) {
            return;
        }
        self.sandbox.side = side;
        // The ridden regiment may be one the new side can't see.
        self.leave_ride();
        self.selected.clear();
        if let Some(drill) = &mut self.drill {
            drill.skip_player = Some(self.sandbox.side);
        }
        self.sandbox.dirty = true;
    }

    /// I: hand the side you command to the computer, raise its level
    /// (Recruit, Veteran, General, Warlord), or take the side back.
    pub(crate) fn cycle_mind(&mut self) {
        let side = self.sandbox.side;
        let next = match self.minds.get(side) {
            None => Some(Difficulty::Recruit),
            Some(m) => Difficulty::ALL.get(m.difficulty().index() + 1).copied(),
        };
        self.set_mind(side, next);
    }

    /// The Place panel's You / Computer switch: take `side` back, or hand it
    /// to the computer. Computer again is its next level, Warlord going round
    /// to Recruit.
    pub(crate) fn hand_side(&mut self, side: PlayerId, computer: bool) {
        if !self.can_place() || usize::from(side) >= self.parties.len() {
            return;
        }
        let next = computer.then(|| {
            self.minds.get(side).map_or(Difficulty::Recruit, |m| {
                Difficulty::from_index((m.difficulty().index() + 1) % Difficulty::ALL.len())
            })
        });
        // You on a side that is yours already changes nothing.
        if next.is_some() || self.minds.get(side).is_some() {
            self.set_mind(side, next);
            self.ui_sound(sounds::UiSound::Select);
        }
    }

    /// Have the computer play `side` at `level`, or nobody but you, and say so.
    fn set_mind(&mut self, side: PlayerId, level: Option<Difficulty>) {
        let name = party_name(&self.parties, side);
        self.sandbox.dirty = true;
        let Some(level) = level else {
            self.minds.remove(side);
            self.tell(format!("You command {name} again."));
            return;
        };
        let persona =
            (self.minds.get(side)).and_then(|m| gc_ai::personality::find(&m.personality().name));
        let who = self.seat_mind(side, level, persona);
        self.tell(format!(
            "The computer ({}, {who}) now plays {name}. I: next level.",
            level.name()
        ));
    }

    /// Seat a computer player on `side`, as `persona` or one picked for its
    /// faction, and give its personality's name.
    pub(crate) fn seat_mind(
        &mut self,
        side: PlayerId,
        level: Difficulty,
        persona: Option<usize>,
    ) -> String {
        let faction = self.faction_of(side);
        let personality = persona.unwrap_or_else(|| {
            gc_ai::personality::pick(faction, self.world.tick_count() ^ u32::from(side))
        });
        let mind = Mind::new(MindConfig {
            party: side,
            difficulty: level,
            personality,
            seed: self.seed ^ (self.matches << 8) ^ u64::from(side),
        });
        let who = mind.personality().name.clone();
        tagged_alloc::scope(Tag::Ai, || self.minds.add(mind));
        who
    }

    /// A side's faction: the lobby's choice, else what most of its
    /// regiments are.
    pub(crate) fn faction_of(&self, side: PlayerId) -> gc_ai::Faction {
        if let Some(f) = self.parties.get(side as usize).and_then(|p| p.faction) {
            return f;
        }
        const N: usize = gc_ai::Faction::ALL.len();
        let mut counts = [0u32; N];
        for r in self.world.regiments.iter().filter(|r| r.owner == side) {
            if let Some(f) = self.units.factions.get(r.unit as usize) {
                counts[f.index()] += 1;
            }
        }
        let best = (0..N).max_by_key(|&f| (counts[f], N - f)).unwrap_or(0);
        if counts[best] == 0 {
            gc_ai::Faction::ALL[usize::from(side) % N]
        } else {
            gc_ai::Faction::ALL[best]
        }
    }

    /// [ and ]: the previous or next type of whatever is being placed.
    pub(crate) fn choose_type(&mut self, step: i32) {
        if self.sandbox.building_tool {
            self.sandbox.building = self.buildings.step(self.sandbox.building, step);
            self.sandbox.dirty = true;
        } else {
            self.choose_unit(step);
        }
    }

    /// [ and ]: the previous or next unit type, for placing and tuning.
    fn choose_unit(&mut self, step: i32) {
        let types = self.units.stats.len() as i32;
        let mut unit = i32::from(self.sandbox.unit);
        // On the roster table, step past the troops the Place panel leaves
        // out (workers, the caravan): they need Conquest's economy.
        for _ in 0..types.max(1) {
            unit = (unit + step).rem_euclid(types.max(1));
            let left_out = self.play == Play::SandboxRoster
                && self
                    .data
                    .conquest_units
                    .get(unit as usize)
                    .is_some_and(roster::left_out);
            if !left_out {
                break;
            }
        }
        self.sandbox.unit = unit as UnitId;
        self.sandbox.dirty = true;
    }

    /// Where a regiment placed now would stand, and its facing: under the
    /// cursor, facing away from the camera.
    fn placement(&self) -> Option<(Vec2, Vec2)> {
        let at = self.ground_under_cursor()?;
        // Facing away from the eye: the way the camera looks along the ground.
        let look = self.active_camera().forward();
        let facing = Vec2::new(look.x, look.z).normalize_or(Vec2::NEG_Y);
        Some((at, facing))
    }

    /// Where a click at `at` puts each of its regiments, side by side, and
    /// which way they face: the nearest enemy, else away from the camera.
    fn spots(&self, at: Vec2, look: Vec2) -> (Vec<Vec2>, Vec2) {
        let side = self.sandbox.side;
        let facing = (self.world.regiments.iter())
            .filter(|r| self.world.hostile(side, r.owner))
            .map(|r| from_fx_vec(r.position) - at)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            .and_then(Vec2::try_normalize)
            .unwrap_or(look);
        let stats = &self.units.stats[self.sandbox.unit as usize];
        let (width, _) = stats.block_size_in(Formation::Line, stats.files, stats.models);
        let step = facing.perp() * (fx_to_f32(width) + 1.0);
        let mid = (self.sandbox.count - 1) as f32 / 2.0;
        let spots = (0..self.sandbox.count)
            .map(|i| at + step * (i as f32 - mid))
            .collect();
        (spots, facing)
    }

    pub(crate) fn place_regiment(&mut self) {
        let Some((at, look)) = self.placement() else {
            return;
        };
        let (spots, facing) = self.spots(at, look);
        let side = self.sandbox.side;
        let mut placed = false;
        for spot in spots {
            if !self.world.nav().standable(side, fx_vec(spot)) {
                continue;
            }
            placed = true;
            self.human_orders.push(PlayerCommand {
                player: side,
                command: gc_sim::Command::SpawnRegiment {
                    unit: self.sandbox.unit,
                    position: fx_vec(spot),
                    facing: gc_fixed::Angle::of_vec(fx_vec(facing)),
                },
            });
        }
        if placed {
            self.ui_sound(sounds::UiSound::Move);
        } else {
            self.refuse("No regiment can stand there.".into());
        }
    }

    /// A right-click while placing: take away the regiment or building under
    /// the cursor. False if there is none, and the click is an order.
    pub(crate) fn remove_under_cursor(&mut self) -> bool {
        let placing = self.sandbox.placing || self.sandbox.building_tool;
        if !placing || self.hud.armed.is_some() || !self.can_place() {
            return false;
        }
        // A drag is an order (a facing, a road), not a removal.
        let clicked = (self.input.right_down.zip(self.input.cursor))
            .is_some_and(|((from, _), to)| (to.x - from.x).hypot(to.y - from.y) < 6.0);
        if !clicked {
            return false;
        }
        let player = self.sandbox.side;
        let command = if let Some(regiment) = self.regiment_containing_cursor() {
            gc_sim::Command::RemoveRegiment { regiment }
        } else if let Some(structure) = self.building_under_cursor(|_| true) {
            gc_sim::Command::RemoveStructure { structure }
        } else {
            return false;
        };
        self.human_orders.push(PlayerCommand { player, command });
        true
    }

    /// K: place buildings instead of regiments, or stop.
    pub(crate) fn toggle_building_tool(&mut self) {
        if self.world.structures().is_none() {
            self.refuse("Buildings can only be placed in the sandbox and Conquest.".into());
            return;
        }
        self.sandbox.building_tool = !self.sandbox.building_tool;
        self.sandbox.placing = false;
        self.hud.armed = None;
        self.sandbox.dirty = true;
    }

    /// Where building `id` would stand with the footprint centred on the
    /// cursor, and why it couldn't: the sandbox's check, or in Conquest
    /// whether a worker of yours could lay it.
    pub(crate) fn building_placement(
        &self,
        id: BuildingId,
    ) -> Option<(BuildingStats, (i32, i32), Option<&'static str>)> {
        let at = self.ground_under_cursor()?;
        let stats = *self.buildings.stats.get(usize::from(id))?;
        let turn = self.sandbox.building_turn;
        let (width, depth) = stats.size(turn);
        let tile = buildings::tile_for(at, width, depth);
        // Conquest asks what a worker may lay; the sandbox only the ground.
        let why = if self.conquest_match() {
            self.world.can_lay(self.sandbox.side, id, tile, turn)
        } else {
            self.world.can_build(id, tile, turn)
        }
        .err()
        .map(buildings::why);
        Some((stats, tile, why))
    }

    pub(crate) fn place_building(&mut self) {
        let Some((_, tile, why)) = self.building_placement(self.sandbox.building) else {
            return;
        };
        if let Some(why) = why {
            self.refuse(why.into());
            return;
        }
        self.human_orders.push(PlayerCommand {
            player: self.sandbox.side,
            command: gc_sim::Command::SpawnStructure {
                building: self.sandbox.building,
                tile: (tile.0 as i16, tile.1 as i16),
                turn: self.sandbox.building_turn,
            },
        });
        self.ui_sound(sounds::UiSound::Move);
    }

    /// Turn the building being placed `quarter_turns` clockwise (negative
    /// the other way).
    pub(crate) fn turn_building(&mut self, quarter_turns: i32) {
        if quarter_turns == 0 {
            return;
        }
        let turns = i32::from(gc_sim::structures::TURNS);
        let turn = i32::from(self.sandbox.building_turn) + quarter_turns;
        self.sandbox.building_turn = turn.rem_euclid(turns) as u8;
        self.sandbox.dirty = true;
    }

    /// The building being placed (one K would place, or a worker lay), if
    /// any.
    pub(crate) fn laying(&self) -> Option<BuildingId> {
        match self.hud.armed {
            Some(hud::Armed::Lay(id)) => Some(id),
            Some(hud::Armed::Wall(..)) => None,
            _ => self.sandbox.building_tool.then_some(self.sandbox.building),
        }
    }

    /// A plate the size of each regiment a click would place.
    pub(crate) fn push_placement_ghost(&mut self) {
        if !self.sandbox.placing {
            return;
        }
        let Some((at, look)) = self.placement() else {
            return;
        };
        let (spots, facing) = self.spots(at, look);
        let stats = &self.units.stats[self.sandbox.unit as usize];
        let (width, depth) = stats.block_size_in(Formation::Line, stats.files, stats.models);
        let [cr, cg, cb] = color_of(&self.parties, self.sandbox.side);
        for spot in spots {
            let color = if self.world.nav().standable(self.sandbox.side, fx_vec(spot)) {
                [cr, cg, cb, 200]
            } else {
                BLOCKED_COLOR
            };
            self.instances.push(BoxInstance {
                pos: spot.to_array(),
                facing: facing.to_array(),
                size: [fx_to_f32(width), PLATE_HEIGHT, fx_to_f32(depth)],
                color,
                lift: 0.0,
            });
        }
    }

    /// Delete: take away the building under the cursor, else the selected
    /// regiments. Shift+Delete clears the field of both.
    pub(crate) fn delete_key(&mut self) {
        let side = self.sandbox.side;
        if self.input.shift {
            self.clear_field();
        } else if let Some(structure) = self.building_under_cursor(|_| true) {
            self.human_orders.push(PlayerCommand {
                player: side,
                command: gc_sim::Command::RemoveStructure { structure },
            });
        } else {
            self.remove_regiments(false);
        }
    }

    /// Take every regiment and building off the field.
    pub(crate) fn clear_field(&mut self) {
        if !self.sandbox_tools() {
            return;
        }
        let side = self.sandbox.side;
        let all: Vec<StructureHandle> = self
            .world
            .structures()
            .map(|s| s.iter().map(|v| v.handle).collect())
            .unwrap_or_default();
        self.human_orders
            .extend(all.into_iter().map(|structure| PlayerCommand {
                player: side,
                command: gc_sim::Command::RemoveStructure { structure },
            }));
        self.remove_regiments(true);
    }

    /// Take the selected regiments off the field, or with `all`
    /// every regiment of every side.
    fn remove_regiments(&mut self, all: bool) {
        let side = self.sandbox.side;
        let selected = self.selected.take_regiments();
        let doomed: Vec<RegimentHandle> = if all {
            self.world.regiments.iter().map(|r| r.handle).collect()
        } else {
            selected
        };
        self.human_orders
            .extend(doomed.into_iter().map(|regiment| PlayerCommand {
                player: side,
                command: gc_sim::Command::RemoveRegiment { regiment },
            }));
    }

    /// The stats panel (') is on screen, which is when the arrows tune. A
    /// replay and the showroom refuse ', and a match starts on the panel's
    /// own text, so the page is never Tuning there.
    pub(crate) fn tuning_shown(&self) -> bool {
        self.sandbox.page == SandboxPage::Tuning
    }

    /// Up and Down pick a stat, Left and Right change it (Shift: ten steps).
    /// Returns whether the key was used.
    pub(crate) fn tune_key(&mut self, code: KeyCode) -> bool {
        let rows = sandbox::TUNABLES.len();
        let step = match code {
            KeyCode::ArrowUp => {
                self.sandbox.row = (self.sandbox.row + rows - 1) % rows;
                0
            }
            KeyCode::ArrowDown => {
                self.sandbox.row = (self.sandbox.row + 1) % rows;
                0
            }
            KeyCode::ArrowLeft => -1,
            KeyCode::ArrowRight => 1,
            _ => return false,
        };
        if step != 0 {
            let unit = self.sandbox.unit;
            let mut stats = self.units.stats[unit as usize];
            let steps = if self.input.shift { step * 10 } else { step };
            (sandbox::TUNABLES[self.sandbox.row].nudge)(&mut stats, steps);
            self.tune(unit, stats.sanitized());
        }
        self.sandbox.dirty = true;
        true
    }

    /// Send new stats for a unit type, and show them straight away.
    fn tune(&mut self, unit: UnitId, stats: UnitStats) {
        self.units.stats[unit as usize] = stats;
        self.human_orders.push(PlayerCommand {
            player: self.sandbox.side,
            command: gc_sim::Command::TuneUnit { unit, stats },
        });
    }

    /// Shift+R: read `data/units.ron` again and tune every type that changed.
    #[cfg(feature = "dev")]
    pub(crate) fn reload_data(&mut self) {
        if self.play.roster_table() {
            let why = if self.play == Play::SandboxRoster {
                "Shift+R reloads the Field types in data/units.ron, not the roster table the sandbox runs on now. Choose a Field type in the Place panel first."
            } else {
                "Shift+R reloads the Field Battle units, so not in Conquest."
            };
            self.refuse(why.into());
            return;
        }
        let Some(dir) = sandbox::disk::data_dir() else {
            self.refuse(
                "Shift+R reloads data/units.ron, but there is none here (run from the repository)."
                    .into(),
            );
            return;
        };
        let (names, stats) = match sandbox::disk::reload(&dir) {
            Ok(fresh) => fresh,
            Err(e) => {
                logln!("grubcraft: reloading data: {e}");
                self.refuse(format!("data/units.ron has a problem: {e}"));
                return;
            }
        };
        // By name, so a row added or removed above a type cannot hand it
        // another type's stats.
        let plan = match sandbox::plan_reload(&self.units.names, &names) {
            Ok(plan) => plan,
            Err(e) => {
                self.refuse(format!("data/units.ron not reloaded: {e}."));
                return;
            }
        };
        let mut changed = 0;
        for &(fresh, running) in &plan.matched {
            let new = stats[fresh].sanitized();
            if new != self.units.stats[running] {
                self.tune(running as UnitId, new);
                changed += 1;
            }
        }
        let mut message = format!("Reloaded data/units.ron: {changed} unit types changed.");
        for (what, names) in [("add", &plan.added), ("remove", &plan.removed)] {
            if !names.is_empty() {
                message += &format!(" Restart to {what}: {}.", names.join(", "));
            }
        }
        self.tell(message);
    }

    #[cfg(not(feature = "dev"))]
    pub(crate) fn reload_data(&mut self) {
        self.refuse("Shift+R reloads data/units.ron in a build made with --features dev.".into());
    }

    /// A key while the light tuning panel is open; true when it took it.
    pub(crate) fn light_key(&mut self, code: KeyCode, repeat: bool, fast: bool) -> bool {
        use atmosphere::TuneKey;
        let key = match code {
            KeyCode::ArrowUp => TuneKey::Up,
            KeyCode::ArrowDown => TuneKey::Down,
            KeyCode::ArrowLeft => TuneKey::Less,
            KeyCode::ArrowRight => TuneKey::More,
            KeyCode::Backspace | KeyCode::Delete => TuneKey::Reset,
            // Holding these down must not repeat them.
            KeyCode::KeyL if repeat => return true,
            KeyCode::KeyL => TuneKey::Land,
            KeyCode::Enter | KeyCode::NumpadEnter if repeat => return true,
            KeyCode::Enter | KeyCode::NumpadEnter => {
                logln!("grubcraft: {}", self.atmosphere.values());
                self.tell("The tuned light is in the log.".into());
                return true;
            }
            _ => return false,
        };
        self.atmosphere.tune_key(key, fast);
        self.sandbox.dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_tools_work_in_the_sandbox_and_replays_only() {
        // (online, watching, conquest, battle)
        let sandbox = sandbox_tools_on(false, false, false, false);
        let replay = sandbox_tools_on(false, true, true, true);
        let conquest = sandbox_tools_on(false, false, true, true);
        let field_battle = sandbox_tools_on(false, false, false, true);
        let online = sandbox_tools_on(true, false, false, true);
        assert!(sandbox && replay);
        assert!(!conquest && !field_battle && !online);
        for code in [KeyCode::KeyL, KeyCode::KeyI, KeyCode::F10, KeyCode::KeyB] {
            assert!(sandbox_tool(code, false, false), "{code:?}");
        }
        // Orders, the clock, the workers' build menu and Tab (which steps
        // through the types selected in any match) are no tools.
        assert!(!sandbox_tool(KeyCode::KeyB, false, true));
        assert!(!sandbox_tool(KeyCode::KeyR, false, false));
        assert!(sandbox_tool(KeyCode::KeyR, true, false));
        for code in [
            KeyCode::KeyQ,
            KeyCode::KeyP,
            KeyCode::Minus,
            KeyCode::KeyC,
            KeyCode::Tab,
        ] {
            assert!(!sandbox_tool(code, false, false), "{code:?}");
        }
    }
}
