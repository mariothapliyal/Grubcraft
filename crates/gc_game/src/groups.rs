//! Control groups and locked armies.

use std::time::Instant;

use crate::selection::{self, Picked};
use crate::{DOUBLE_TAP, Running, army_label, buildings, sounds};
use gc_audio::VoiceLine;
use gc_match::battle;
use gc_sim::RegimentHandle;
use gc_sim::arrange::Army;

impl Running {
    /// Number keys: Ctrl/Cmd+n saves the selection as group n (with Alt,
    /// moving it there and out of every other group; with Shift, locked as an
    /// army that keeps its shape between orders), Alt+n sends the selection
    /// to join army n, n recalls it (Shift adds it), and n twice quickly
    /// centres the camera on it.
    pub(crate) fn control_group(&mut self, n: usize) {
        if self.input.command && self.input.shift {
            self.lock_army(n);
            return;
        }
        if self.input.command {
            if self.input.alt {
                self.steal_into(n);
            } else if !self.selected.is_nothing() {
                self.save_group(n);
            }
            return;
        }
        if self.input.alt {
            self.join_army(n);
            return;
        }
        self.recall_group(n);
    }

    /// Make the selection, regiments or buildings, group n.
    fn save_group(&mut self, n: usize) {
        self.control_groups[n].clear();
        self.control_groups[n].extend_from_slice(self.selected.regiments());
        self.hands.building_groups[n].clear();
        self.hands.building_groups[n].extend_from_slice(self.selected.structures());
        if self.armies[n].take().is_some() {
            self.tell(format!("Group {} saved: no longer an army.", army_label(n)));
        }
    }

    /// Ctrl/Cmd+Alt+n: move the selection into group n and out of the rest.
    /// An army stays one: its next order gives the newcomers their places.
    fn steal_into(&mut self, n: usize) {
        let regiments = self.selected.regiments().to_vec();
        let buildings = self.selected.structures().to_vec();
        // A group holds regiments, or buildings of one type.
        if !regiments.is_empty() {
            self.hands.building_groups[n].clear();
        } else if let Some(&first) = buildings.first() {
            self.control_groups[n].clear();
            self.armies[n] = None;
            let kind = self.building_of(first);
            if (self.hands.building_groups[n].iter()).any(|&h| self.building_of(h) != kind) {
                self.hands.building_groups[n].clear();
            }
        }
        let gained = selection::steal(&mut self.control_groups, n, &regiments);
        selection::steal(&mut self.hands.building_groups, n, &buildings);
        if gained && self.armies[n].is_some() {
            self.tell(format!(
                "Moved into army {}: they take their places on its next order.",
                army_label(n)
            ));
        }
        // One regiment left is no army.
        for (army, group) in self.armies.iter_mut().zip(&self.control_groups) {
            if group.len() < 2 {
                *army = None;
            }
        }
    }

    /// Select group n (Shift adds it), and centre on it when asked twice.
    pub(crate) fn recall_group(&mut self, n: usize) {
        let (regiments, side) = (&self.world.regiments, self.sandbox.side);
        self.control_groups[n].retain(|&h| regiments.get(h).is_some_and(|r| r.owner == side));
        let structures = self.world.structures();
        self.hands.building_groups[n]
            .retain(|&h| structures.and_then(|s| s.owner(h)) == Some(side));
        if self.hands.building_groups[n].is_empty() {
            if !self.input.shift {
                self.selected.clear_regiments();
            }
            for &h in &self.control_groups[n] {
                self.selected.add(h);
            }
        } else {
            let group = &self.hands.building_groups[n];
            let kind = |h| structures.and_then(|s| s.get(h)).map(|s| s.building);
            // Buildings of one type at a time.
            let mut all =
                if self.input.shift && self.selected.structure().and_then(kind) == kind(group[0]) {
                    self.selected.structures().to_vec()
                } else {
                    Vec::new()
                };
            for &h in group {
                if !all.contains(&h) {
                    all.push(h);
                }
            }
            self.selected.select_structures(all);
        }
        if !self.selected.is_nothing() {
            self.ui_sound(sounds::UiSound::Select);
            self.voice_line(VoiceLine::Select);
        }
        let now = Instant::now();
        let double = matches!(self.last_group_key, Some((k, t)) if k == n && now - t < DOUBLE_TAP);
        self.last_group_key = Some((n, now));
        if double && let Some(centre) = self.group_centre(n) {
            self.look_at(centre);
        }
    }

    /// Ctrl/Cmd+Shift+n: save the selection as group n and lock it as an
    /// army, keeping the shape it stands in now for its group orders. A
    /// refusal leaves group n as it was.
    fn lock_army(&mut self, n: usize) {
        if self.watching.is_some() {
            self.refuse("That is off while you watch a replay.".into());
            return;
        }
        self.fill_group();
        let Some(army) = Army::lock(&self.group) else {
            self.refuse("Select two or more regiments to make an army.".into());
            return;
        };
        self.control_groups[n].clear();
        self.control_groups[n].extend_from_slice(self.selected.regiments());
        self.hands.building_groups[n].clear();
        self.armies[n] = Some(army);
        self.ui_sound(sounds::UiSound::Select);
        self.tell(format!(
            "Army {}: its {} regiments keep this shape on every group order. Alt+{n} sends others to join it.",
            army_label(n),
            self.selected.regiments().len()
        ));
    }

    /// The army the selection is, all of it and nothing else, if any.
    pub(crate) fn army_selected(&self) -> Option<usize> {
        let regiments = &self.world.regiments;
        let selected = (self.selected.regiments().iter())
            .filter(|&&h| regiments.get(h).is_some())
            .count();
        if selected < 2 {
            return None;
        }
        (0..self.armies.len()).find(|&n| {
            let mut alive =
                (self.control_groups[n].iter()).filter(|&&h| regiments.get(h).is_some());
            self.armies[n].is_some()
                && alive.clone().count() == selected
                && alive.all(|h| self.selected.regiments().contains(h))
        })
    }

    /// Alt+n: the selected regiments not in army n join it: each is sent to
    /// the place the army's shape has for it about where the army stands
    /// now (a free place of its kind, or behind), and the army keeps them.
    fn join_army(&mut self, n: usize) {
        if self.watching.is_some() {
            self.refuse("That is off while you watch a replay.".into());
            return;
        }
        let Some(mut army) = self.armies[n].clone() else {
            self.refuse(format!(
                "Group {} is not an army: Ctrl+Shift+{n} makes the selection one.",
                army_label(n)
            ));
            return;
        };
        let (regiments, side) = (&self.world.regiments, self.sandbox.side);
        self.control_groups[n].retain(|&h| regiments.get(h).is_some_and(|r| r.owner == side));
        let newcomers: Vec<RegimentHandle> = (self.selected.regiments().iter().copied())
            .filter(|h| !self.control_groups[n].contains(h))
            .filter(|&h| regiments.get(h).is_some_and(|r| r.owner == side))
            .collect();
        if newcomers.is_empty() {
            self.refuse(format!(
                "Select regiments to send to army {}.",
                army_label(n)
            ));
            return;
        }
        let members: Vec<RegimentHandle> = (self.control_groups[n].iter())
            .chain(&newcomers)
            .copied()
            .collect();
        self.fill_group_with(&members);
        // An army on the march is joined where it is going.
        for m in self
            .group
            .iter_mut()
            .filter(|m| !newcomers.contains(&m.handle))
        {
            if let Some(goal) = self.world.goal(m.handle) {
                m.position = goal;
                m.facing = self.world.goal_facing(m.handle).unwrap_or(m.facing);
            }
        }
        let brigade = if newcomers.len() > 1 {
            self.next_brigade()
        } else {
            0
        };
        self.group_commands.clear();
        if !army.join(&mut self.group, brigade, &mut self.group_commands) {
            self.refuse(format!(
                "Army {} is out of its shape: order it as a whole once, then send others to join it.",
                army_label(n)
            ));
            return;
        }
        battle::shift_into_zone(&self.world, self.sandbox.side, &mut self.group_commands);
        self.armies[n] = Some(army);
        self.control_groups[n].extend_from_slice(&newcomers);
        let k = newcomers.len();
        self.selected = Picked::from(newcomers);
        self.send_planned(false, false, false);
        self.tell(format!(
            "Sent {k} {} to join army {}.",
            buildings::plural(k, "regiment", "regiments"),
            army_label(n)
        ));
    }
}
