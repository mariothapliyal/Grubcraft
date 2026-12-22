//! Control groups and locked armies.

use std::time::Instant;

use gc_audio::VoiceLine;
use gc_match::battle;
use gc_sim::RegimentHandle;
use gc_sim::arrange::Army;
use glam::Vec2;

use crate::convert::from_fx_vec;
use crate::selection::Picked;
use crate::{DOUBLE_TAP, Running, army_label, buildings, sounds};

impl Running {
    /// Number keys: Ctrl/Cmd+n saves the selection as group n (with
    /// Shift, locked as an army that keeps its shape between orders),
    /// Alt+n sends the selection to join army n, n recalls it (Shift adds
    /// it), and n twice quickly centres the camera on it.
    pub(crate) fn control_group(&mut self, n: usize) {
        if self.input.command && self.input.shift {
            self.lock_army(n);
            return;
        }
        if self.input.command {
            self.control_groups[n].clear();
            self.control_groups[n].extend_from_slice(self.selected.regiments());
            if self.armies[n].take().is_some() {
                self.tell(format!("Group {} saved: no longer an army.", army_label(n)));
            }
            return;
        }
        if self.input.alt {
            self.join_army(n);
            return;
        }
        let (regiments, side) = (&self.world.regiments, self.sandbox.side);
        self.control_groups[n].retain(|&h| regiments.get(h).is_some_and(|r| r.owner == side));
        if !self.input.shift {
            self.selected.clear_regiments();
        }
        for &h in &self.control_groups[n] {
            self.selected.add(h);
        }
        if !self.selected.regiments().is_empty() {
            self.ui_sound(sounds::UiSound::Select);
            self.voice_line(VoiceLine::Select);
        }
        let now = Instant::now();
        let double = matches!(self.last_group_key, Some((k, t)) if k == n && now - t < DOUBLE_TAP);
        self.last_group_key = Some((n, now));
        if double && !self.control_groups[n].is_empty() {
            let sum: Vec2 = self.control_groups[n]
                .iter()
                .filter_map(|&h| self.world.regiments.position(h))
                .map(from_fx_vec)
                .sum();
            let centre = sum / self.control_groups[n].len() as f32;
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
