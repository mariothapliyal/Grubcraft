//! How a wall gives way (docs/26-fortifications.md, "Walls weaken in
//! steps"): a wall tile loses its worth a step at a time as it is beaten
//! down, not all at once when it falls.
//!
//! - **Cracked** ([`CRACKED_PERMILLE`]): to be seen; it holds as before.
//! - **Bare** ([`BARE_PERMILLE`]): its battlements are gone, and cover those
//!   on it less ([`BARE_COVER_PERCENT`]).
//! - **Gap** ([`GAP_PERMILLE`]): foot of either side squeeze through it, a
//!   tile wide. Heavy cavalry, monsters and engines ([`Load`]) don't fit:
//!   they need a full breach, a gate or a ramp. Nobody can stand on it, so
//!   it cuts the walkway in two, and it holds back no flood. (A Choir wall
//!   its own side walks through, [`crate::structures::PASS`], is light: it
//!   gets no gap, and stands till it falls or its power is cut.)
//! - Then it falls, and the **breach** is open to all.
//!
//! Mending takes the steps back, and a gap is walled up again at
//! [`SHUT_PERMILLE`] once nobody is in it. Work on a wall with an enemy
//! close by ([`UNDER_FIRE_TILES`]) goes on at [`UNDER_FIRE_PERCENT`] of the
//! pace.

use crate::nav::{Load, Nav};
use crate::regiments::Regiments;
use crate::stances::Stances;
use crate::structures::Structures;
use crate::veins::within;

/// Hit points left (in thousandths of the whole) at or below which a wall
/// tile is cracked, bare and a gap, and at which a gap is shut again.
pub const CRACKED_PERMILLE: u16 = 750;
pub const BARE_PERMILLE: u16 = 500;
pub const GAP_PERMILLE: u16 = 250;
pub const SHUT_PERMILLE: u16 = 350;
/// What arrows do to those on a wall whose battlements are gone, in percent
/// of their damage (a sound one's is
/// [`crate::manning::WALL_COVER_PERCENT`]).
pub const BARE_COVER_PERCENT: u64 = 75;
/// How near an enemy regiment keeps a wall's builders under fire, tiles.
pub const UNDER_FIRE_TILES: i32 = 8;
/// The pace of their work then, in percent.
pub const UNDER_FIRE_PERCENT: u32 = 50;

/// How far gone a wall tile is (see the module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Wear {
    #[default]
    Sound,
    Cracked,
    Bare,
    Gap,
}

impl Structures {
    /// How far gone building slot `i` is: sound unless a finished tile of a
    /// drawn wall.
    pub(crate) fn wear_of(&self, i: usize) -> Wear {
        if !self.weakens(i) {
            return Wear::Sound;
        }
        let left = self.left_permille(i);
        match () {
            () if self.gapped[i] => Wear::Gap,
            () if left <= BARE_PERMILLE => Wear::Bare,
            () if left <= CRACKED_PERMILLE => Wear::Cracked,
            () => Wear::Sound,
        }
    }

    /// Whether building slot `i` is a wall that weakens in steps.
    fn weakens(&self, i: usize) -> bool {
        self.is_line(i)
            && !self.is_gate(i)
            && self.finished(i)
            && self.stats_of(i).role == crate::structures::Role::Wall
    }

    /// Open a gap in each wall beaten down that far, and shut those mended
    /// and clear. The walls' doors follow (see
    /// [`Structures::work_gates`]).
    pub(crate) fn open_gaps(&mut self, regs: &Regiments, nav: &mut Nav) {
        for i in 0..self.gapped.len() {
            // (Most walls, most ticks, are sound.)
            if !self.gapped[i] && !(self.stands(i) && self.hurt(i)) {
                continue;
            }
            if !self.stands(i) || !self.weakens(i) || self.is_door(i) {
                continue;
            }
            let left = self.left_permille(i);
            let foot = self.footprint(i);
            let clear = || {
                (0..regs.alive.len()).all(|r| {
                    !regs.alive[r] || regs.on_wall[r] || !within(foot, regs.position[r], 1)
                })
            };
            if !self.gapped[i] && left <= GAP_PERMILLE {
                self.set_gap(i, true, nav, regs);
            } else if self.gapped[i] && left >= SHUT_PERMILLE && clear() {
                self.set_gap(i, false, nav, regs);
            }
        }
    }

    /// Wall slot `i` is a gap (`on`), too tight for heavy loads, or no
    /// longer one.
    pub(crate) fn set_gap(&mut self, i: usize, on: bool, nav: &mut Nav, regs: &Regiments) {
        if self.gapped[i] == on {
            return;
        }
        self.gapped[i] = on;
        nav.freeing(false, |nav| {
            for load in [Load::Heavy, Load::Engine] {
                if regs.weighs(load) {
                    nav.set_barred_all(load, &[self.footprint(i)], on, regs);
                }
            }
        });
    }

    /// Once a second: the walls whose builders an enemy is close by.
    pub(crate) fn note_fire(&mut self, regs: &Regiments, stances: &Stances) {
        for i in 0..self.under_fire.len() {
            let worked =
                self.stands(i) && self.wall_piece(i) && (!self.finished(i) || self.hurt(i));
            self.under_fire[i] = worked && {
                let (foot, owner) = (self.footprint(i), self.owner_of(i));
                (0..regs.alive.len()).any(|r| {
                    regs.alive[r]
                        && !regs.morale_state[r].broken()
                        && stances.hostile(owner, regs.owner[r])
                        && within(foot, regs.position[r], UNDER_FIRE_TILES)
                })
            };
        }
    }
}
