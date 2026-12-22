//! Difficulty levels (docs/18-ai.md, "Difficulty").
//!
//! Every level plays by exactly the same rules and sees exactly what its
//! player could see. Levels differ only in how well they think: how quickly
//! they react, how many orders a minute they can give, which tactics they
//! know, and how often they slip. The fourth, Warlord, also rehearses its
//! big decisions in a scratch copy of the battle (see [`crate::rehearsal`]).

use crate::captain::Doctrine;
use crate::river::RiverUse;
use gc_sim::TICKS_PER_SECOND;

use crate::perception::TICKS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Difficulty {
    Recruit,
    Veteran,
    General,
    Warlord,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Recruit,
        Difficulty::Veteran,
        Difficulty::General,
        Difficulty::Warlord,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Recruit => "Recruit",
            Difficulty::Veteran => "Veteran",
            Difficulty::General => "General",
            Difficulty::Warlord => "Warlord",
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Difficulty {
        Difficulty::ALL[i.min(Difficulty::ALL.len() - 1)]
    }

    pub fn knobs(self) -> Knobs {
        match self {
            Difficulty::Recruit => Knobs {
                reaction_ticks: 30,
                orders_per_minute: 20,
                think_ticks: 10,
                doctrines: &[Doctrine::HoldTheLine, Doctrine::HammerAndAnvil],
                reserve: false,
                morale_targeting: false,
                timed_hammer: false,
                save_wavering: false,
                relief: false,
                second_line: 0,
                finish_bloodied: false,
                focus_fire: false,
                ground: false,
                read_ground: false,
                team_play: true,
                engage_tiles: 14.0,
                hunt_leash: 120.0,
                slip_percent: 35,
                slip_gap_ticks: 10 * TICKS_PER_SECOND,
                rehearse: false,
                stances: false,
                casts_well: false,
                river: RiverUse::Reads,
            },
            Difficulty::Veteran => Knobs {
                reaction_ticks: 16,
                orders_per_minute: 45,
                think_ticks: 7,
                doctrines: &Doctrine::ALL,
                reserve: true,
                morale_targeting: false,
                // Regiments hold until bloodied (docs/05, "Morale"): a
                // flank charge breaks nobody by shock alone, so cavalry kept
                // back for an opening is wasted while the lines grind. It
                // goes in with the line, and the line closes from further
                // off. Only the Warlord, who rehearses, still times it.
                timed_hammer: false,
                save_wavering: true,
                relief: false,
                second_line: 0,
                finish_bloodied: false,
                focus_fire: true,
                ground: true,
                read_ground: true,
                team_play: true,
                engage_tiles: 15.0,
                hunt_leash: 55.0,
                slip_percent: 10,
                slip_gap_ticks: 30 * TICKS_PER_SECOND,
                rehearse: false,
                stances: true,
                casts_well: true,
                river: RiverUse::Times,
            },
            Difficulty::General => Knobs {
                reaction_ticks: 12,
                orders_per_minute: 90,
                think_ticks: 2,
                doctrines: &Doctrine::ALL,
                reserve: true,
                // Morale targeting aimed at enemies wavering early, which no
                // longer happens since regiments hold until bloodied; without
                // it, looking twice as often and closing from 15 tiles, the
                // General beats the Veteran about 60% of the time (45 to 50%
                // before), docs/18.
                morale_targeting: false,
                // Regiments hold until bloodied (docs/05, "Morale"): a
                // flank charge breaks nobody by shock alone, so cavalry kept
                // back for an opening is wasted while the lines grind. It
                // goes in with the line, and the line closes from further
                // off. Only the Warlord, who rehearses, still times it.
                timed_hammer: false,
                save_wavering: true,
                relief: false,
                second_line: 0,
                finish_bloodied: false,
                focus_fire: true,
                ground: true,
                read_ground: true,
                team_play: true,
                engage_tiles: 15.0,
                hunt_leash: 40.0,
                slip_percent: 2,
                slip_gap_ticks: 90 * TICKS_PER_SECOND,
                rehearse: false,
                stances: true,
                casts_well: true,
                river: RiverUse::Uses,
            },
            Difficulty::Warlord => Knobs {
                reaction_ticks: 5,
                orders_per_minute: 150,
                think_ticks: 4,
                doctrines: &Doctrine::ALL,
                reserve: true,
                morale_targeting: true,
                timed_hammer: true,
                save_wavering: true,
                relief: false,
                second_line: 0,
                finish_bloodied: false,
                focus_fire: true,
                ground: true,
                read_ground: true,
                team_play: true,
                engage_tiles: 18.0,
                hunt_leash: 40.0,
                slip_percent: 0,
                slip_gap_ticks: 90 * TICKS_PER_SECOND,
                rehearse: true,
                stances: true,
                casts_well: true,
                river: RiverUse::Masters,
            },
        }
    }
}

/// What a difficulty level changes.
#[derive(Clone, Copy, Debug)]
pub struct Knobs {
    /// Ticks between deciding an order and sending it (1.5 s to 0.25 s).
    pub reaction_ticks: u32,
    /// Orders it can give in a minute. One group order (a line moving
    /// together) counts once, like a player's right-drag.
    pub orders_per_minute: u32,
    /// Ticks between looks at the battle.
    pub think_ticks: u32,
    /// Battle plans it knows.
    pub doctrines: &'static [Doctrine],
    /// Keeps a regiment back to plug gaps and catch flankers.
    pub reserve: bool,
    /// Picks targets to start rout cascades and avoids wasting effort on
    /// regiments that never rout.
    pub morale_targeting: bool,
    /// Holds its hammer until the enemy line is locked in melee.
    pub timed_hammer: bool,
    /// Pulls wavering regiments out of the line before they break.
    pub save_wavering: bool,
    /// Relieves a tired line: a regiment about to be able to break falls
    /// back once a fresher one has its enemy (docs/18-ai.md, "Relief").
    pub relief: bool,
    /// Keeps this share of a line of [`SECOND_FROM`](crate::captain) or
    /// more behind it as a second one, percent.
    pub second_line: u8,
    /// Goes for enemies bloodied enough to break.
    pub finish_bloodied: bool,
    /// Several regiments gang up on one enemy to make local odds, each
    /// where there is room for it beside the others (rather than pushing
    /// into them, which throws both out of order).
    pub focus_fire: bool,
    /// Picks its ground: anchors a flank on a cliff, takes high ground,
    /// waits behind water for the enemy to cross.
    pub ground: bool,
    /// Reads what the ground does in a fight (docs/18-ai.md, "Reading the
    /// ground"): holds a hill rather than attack up one, shelters from
    /// better archers in a wood, keeps its cavalry out of the trees, and
    /// crosses water at a ford, together; and sets woods an enemy stands
    /// in alight when it can ([`crate::firing`]).
    pub read_ground: bool,
    /// Plays its part in a team game (docs/18-ai.md, "Team games"): weighs
    /// the fight against the enemies coming at its side, not every army on
    /// the field; takes its own stretch of a front shared with its allies;
    /// lets two other sides wear each other down.
    pub team_play: bool,
    /// How close (tiles between blocks) an enemy gets before a line
    /// regiment charges it.
    pub engage_tiles: f32,
    /// How far from its army a hunter chases routers, tiles.
    pub hunt_leash: f32,
    /// Chance, percent, of a deliberate slip each time it could make one
    /// (charging too early, chasing too far, leaving a flank open).
    pub slip_percent: u32,
    /// Shortest time between two slips, ticks.
    pub slip_gap_ticks: u32,
    /// Rehearses its plan in a scratch copy of the battle before committing
    /// to it (see [`crate::rehearsal`]).
    pub rehearse: bool,
    /// Gives the orders of docs/05-combat.md, "Hold, Skirmish and Run":
    /// its archers skirmish, its line stands fast to receive a charge, its
    /// hammer and hunters run in, its cavalry charges in a wedge, and it
    /// marches far from the enemy in column (see [`crate::stances`]).
    pub stances: bool,
    /// Its heroes cast where an ability takes in most, and keep the
    /// ultimate for a moment worth it (see [`crate::casting`]).
    pub casts_well: bool,
    /// What it does with the rivers' floods (see [`crate::river`]).
    pub river: RiverUse,
}

impl Knobs {
    pub fn knows(&self, d: Doctrine) -> bool {
        self.doctrines.contains(&d)
    }

    /// Reaction time in seconds, for display.
    pub fn reaction_seconds(&self) -> f32 {
        self.reaction_ticks as f32 / TICKS
    }
}
