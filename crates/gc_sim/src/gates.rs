//! Gates open and shut (docs/26-fortifications.md, stage 2).
//!
//! A gate ([`GATE`]) is a wall its owner's side walks through: in the
//! walking grid its cells are a *door* (see [`Nav::set_door`]), open ground
//! to the sides it lets through and wall to the rest, so enemy routes treat
//! a shut gate as wall and friendly routes run through it. Its owner sets
//! it ([`crate::Command::SetGate`]) to:
//! - **Auto** (the default): it opens as its side's regiments march up to
//!   it, within [`GATE_REACH`] of it with somewhere to go, or stand in the
//!   gateway, and shuts [`GATE_HOLD`] after the last has gone. Open, it
//!   lets anyone through: a rout back through the gate can carry the
//!   pursuers in with it.
//! - **Locked**: shut to everyone, its own side too.
//! - **Open**: held open to everyone, for a sally.
//!
//! A gate going up is a wall to everyone until it is finished.
//!
//! A Choir wall ([`PASS`]) is a door too, always open to its own side and
//! shut to the rest while it has power; without power it drops, open to
//! everyone, so cutting the power opens the base. It has no setting.

use crate::nav::{Door, Nav};
use crate::regiments::Regiments;
use crate::stances::Stances;
use crate::steering::Steering;
use crate::structures::{GATE, PASS, Structures};
use crate::veins::within;
use crate::{StateHasher, TICKS_PER_SECOND};

/// How a gate is set (see the module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum GateMode {
    #[default]
    Auto = 0,
    Locked = 1,
    Open = 2,
}

impl GateMode {
    pub const ALL: [GateMode; 3] = [GateMode::Auto, GateMode::Locked, GateMode::Open];

    pub fn from_u8(v: u8) -> Option<GateMode> {
        GateMode::ALL.get(usize::from(v)).copied()
    }
}

/// How near its walls, in tiles, a marching regiment of its side opens an
/// Auto gate.
pub const GATE_REACH: i32 = 4;
/// How near its walls, in tiles, a regiment of its side stands in the
/// gateway: the gate stays open over it, whatever it is doing.
pub const GATEWAY: i32 = 1;
/// Ticks an Auto gate stays open after the last regiment that opened it
/// has gone (2 s), so it doesn't swing open and shut with every step.
pub const GATE_HOLD: u16 = 2 * TICKS_PER_SECOND as u16;

/// A door shut to everyone, and one open to everyone.
const SHUT: Door = Door {
    own: false,
    others: false,
};
const OPEN: Door = Door {
    own: true,
    others: true,
};
/// A door open to its own side only: a powered wall it walks through.
const OWN_ONLY: Door = Door {
    own: true,
    others: false,
};

impl Structures {
    /// Whether building slot `i` is a gate.
    pub(crate) fn is_gate(&self, i: usize) -> bool {
        self.flags_of(i) & GATE != 0
    }

    /// Whether building slot `i` is a piece of a wall line: a wall tile or
    /// a gate.
    pub(crate) fn wall_piece(&self, i: usize) -> bool {
        self.stats_of(i).role == crate::structures::Role::Wall || self.is_gate(i)
    }

    /// Whether building slot `i` is a door in the walking grid: a gate, or
    /// a wall its side walks through.
    pub(crate) fn is_door(&self, i: usize) -> bool {
        self.flags_of(i) & (GATE | PASS) != 0
    }

    /// Set building slot `i`'s gate (the caller has checked it is one).
    /// A new setting drops any hold left over from the last time it stood
    /// on Auto: Locked and Open never count the hold down, so a gate
    /// locked just after its side went through would otherwise stand open
    /// to everyone for that hold the moment it is set back to Auto, with
    /// no one of its side near it. Its first Auto tick holds it open again
    /// if its side is still about.
    pub(crate) fn set_gate(&mut self, i: usize, mode: GateMode) {
        if self.gate[i] != mode {
            self.gate_hold[i] = 0;
        }
        self.gate[i] = mode;
    }

    /// Open and shut every finished gate as its setting and the regiments
    /// about it say, bringing the walking grid up to date for each that
    /// changed.
    pub(crate) fn work_gates(
        &mut self,
        regs: &Regiments,
        nav: &mut Nav,
        stances: &Stances,
        steering: &Steering,
        tick: u32,
    ) {
        for i in 0..self.gate_door.len() {
            let door = self.is_door(i) || self.gapped[i] || self.gate_door[i].others;
            if !self.stands(i) || !door || !self.finished(i) {
                continue;
            }
            let now = match self.gate[i] {
                // A wall beaten down to a gap (see [`crate::breaches`]).
                _ if self.gapped[i] => OPEN,
                _ if !self.is_door(i) => SHUT,
                // A wall its side walks through, while it has power.
                _ if !self.is_gate(i) && self.powered(i) => OWN_ONLY,
                _ if !self.is_gate(i) => OPEN,
                // Enemies on the wall over it are at the winch.
                _ if self.winched[i] >= crate::manning::along::WINCH_SECONDS => OPEN,
                GateMode::Locked => SHUT,
                GateMode::Open => OPEN,
                GateMode::Auto => {
                    let foot = self.footprint(i);
                    let owner = self.owner_of(i);
                    let called = (0..regs.alive.len()).any(|r| {
                        regs.alive[r]
                            // Not those up on its walkway or the wall.
                            && !regs.on_wall[r]
                            && stances.allied(owner, regs.owner[r])
                            && (within(foot, regs.position[r], GATEWAY)
                                // A hero walking by hand has somewhere to go
                                // too (it holds no target of its own).
                                || (regs.target[r].is_some()
                                    || steering.walking(regs, r, tick))
                                    && within(foot, regs.position[r], GATE_REACH))
                    });
                    if called {
                        self.gate_hold[i] = GATE_HOLD;
                    } else {
                        self.gate_hold[i] = self.gate_hold[i].saturating_sub(1);
                    }
                    Door {
                        own: true,
                        others: self.gate_hold[i] > 0,
                    }
                }
            };
            self.swing(i, now, nav, regs);
        }
    }

    /// Shut building slot `i`'s door to everyone (it is coming down).
    pub(crate) fn shut_door(&mut self, i: usize, nav: &mut Nav, regs: &Regiments) {
        self.swing(i, SHUT, nav, regs);
        self.set_gap(i, false, nav, regs);
    }

    /// Set building slot `i`'s door to `now`, bringing the walking grid up
    /// to date if that changes it.
    fn swing(&mut self, i: usize, now: Door, nav: &mut Nav, regs: &Regiments) {
        if now != self.gate_door[i] {
            nav.set_door(
                self.footprint(i),
                self.owner_of(i),
                self.gate_door[i],
                now,
                regs,
            );
            self.gate_door[i] = now;
        }
    }

    pub(crate) fn hash_gate(&self, i: usize, h: &mut StateHasher) {
        h.u8(self.gate[i] as u8);
        h.u8(u8::from(self.gate_door[i].own) | u8::from(self.gate_door[i].others) << 1);
        h.u16(self.gate_hold[i]);
        if self.winched[i] > 0 {
            h.u8(self.winched[i]);
        }
    }
}
