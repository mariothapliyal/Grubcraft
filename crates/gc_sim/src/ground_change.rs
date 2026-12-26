//! Ground cleared of its growth, and the pathfinding told of ground that
//! changed.

use alloc::vec::Vec;

use crate::{Growth, World, clearing, rivers};

impl World {
    /// A tick of workers clearing land (see [`clearing`]): timber paid,
    /// the cleared tiles opened, and buildings laid on cleared footprints.
    pub(super) fn clear_land(&mut self) {
        let Some(c) = &mut self.conquest else {
            return;
        };
        c.clearing.update(
            &mut self.regiments,
            &self.units,
            &c.units,
            &self.terrain,
            &self.flood.rivers,
        );
        if c.clearing.done.is_empty() {
            return;
        }
        // Taken out and put back, so the list keeps its room. The cleared
        // tiles change the ground together, before any building is laid.
        let done = core::mem::take(&mut c.clearing.done);
        let tick = self.tick;
        for d in &done {
            match *d {
                clearing::Done::Tile {
                    x,
                    y,
                    owner,
                    pays,
                    burnt,
                    logs,
                } => {
                    c.economy.earn_grub(owner, pays, &self.regiments, &c.units);
                    let rivers = &mut self.flood.rivers;
                    if logs > 0 {
                        rivers.fell_in(&self.terrain, x, y, logs, owner, tick);
                    } else if burnt {
                        // Bank woods burnt off topple as a fire's do.
                        rivers.topple(&self.terrain, x, y, tick);
                    }
                }
                clearing::Done::Unjam { x, y, owner, mass } => {
                    if self.flood.rivers.pull_jam(x, y, mass) {
                        let grub = rivers::debris::piers::UNJAM_GRUB;
                        c.economy.earn_grub(owner, grub, &self.regiments, &c.units);
                    }
                }
                clearing::Done::Raft { x, y, owner } => {
                    // Paid for only when the raft goes in.
                    let raft = rivers::debris::RAFT_GRUB;
                    if c.economy.can_afford(owner, raft, 0)
                        && self.flood.rivers.dump(&self.terrain, x, y, owner, tick)
                    {
                        c.economy.spend(owner, raft, 0);
                    }
                }
                _ => {}
            }
        }
        self.change_ground(done.iter().filter_map(|d| match *d {
            clearing::Done::Tile { x, y, burnt, .. } => Some((x, y, burnt)),
            _ => None,
        }));
        for d in &done {
            match *d {
                clearing::Done::Tile { .. }
                | clearing::Done::Raft { .. }
                | clearing::Done::Unjam { .. } => {}
                clearing::Done::Lay { r, pledge } => {
                    if let Some(c) = &mut self.conquest {
                        c.lay_pledged(r, pledge, &mut self.nav, &mut self.regiments, &self.terrain);
                    }
                }
                clearing::Done::Refund { pledge } => {
                    if let Some(c) = &mut self.conquest {
                        c.economy.refund(pledge.owner, pledge.grub, pledge.marrow);
                    }
                }
            }
        }
        if let Some(c) = &mut self.conquest {
            c.clearing.done = done;
        }
    }

    /// The one way the ground changes mid-match (docs/32-changing-land.md):
    /// nothing grows on `tiles` any more. Their cover goes, thicket stops
    /// standing on the walkable grid, the change goes into the state hash,
    /// and the game is told ([`crate::events::Event::Cleared`]). Tiles with nothing
    /// growing are left as they are.
    pub(crate) fn change_ground(&mut self, tiles: impl IntoIterator<Item = (i32, i32, bool)>) {
        let mut thicket = Vec::new();
        let mut going = Vec::new();
        for (x, y, burnt) in tiles {
            // Nothing to change (and no copy of a shared terrain made)
            // where nothing grows.
            if self.terrain.growth(x, y) == Growth::Open {
                continue;
            }
            let Some(was) = self.terrain.clear(x, y) else {
                continue;
            };
            if was == Growth::Thicket {
                thicket.push([x, y, 1, 1]);
            }
            going.push((x, y, self.terrain.going_percent(x, y)));
            if !self.scratch {
                self.events.cleared(x, y, was, burnt);
            }
            // Nothing is left to burn there (cleared by workers; a tile
            // that burned out is out of the fires already).
            self.fires.put_out(x, y);
        }
        if !thicket.is_empty() {
            self.nav.set_built_all(&thicket, false, &self.regiments);
        }
        // Routes price the ground anew: open where woods stood.
        if !going.is_empty() {
            self.nav.set_going(&going, &self.regiments);
        }
    }
}
