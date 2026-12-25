//! How a Conquest mind's level plays the long game (docs/18-ai.md,
//! "Difficulty"): the economy it keeps up and how it picks its fights. The
//! battle side of a level is in [`crate::difficulty::Knobs`].

use super::opening::Opening;
use super::pace::Pace;
use super::spymaster::Read;
use crate::difficulty::Difficulty;
use crate::perception::TICKS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strategy {
    /// Marrow in store at which it stops gathering more: Marrow it has no
    /// use for yet is Grub, and soldiers, it could have had.
    pub marrow_enough: u32,
    /// Weighs an attack against the army an enemy likely has, not only the
    /// part of it that it has seen.
    pub reckons: bool,
    /// Share of the workers its nodes take that it keeps, percent: a
    /// Recruit leaves seeps part worked. (The Choir's workers only build,
    /// so it keeps its few whatever the level.)
    pub workers_percent: u8,
    /// Production buildings it keeps per tier.
    pub producers_per_tier: u8,
    /// How hard it presses: its army's growth and its attacks.
    pub pace: Pace,
    /// Weighs its army against the enemy's, as far as it knows it, before
    /// it sets out, and goes for the enemy it has the best odds against.
    pub weighs_odds: bool,
    /// Draws its army off from a fight it is losing, and brings it home
    /// (see [`super::withdraw`]); without it a beaten army fights on where
    /// it stands.
    pub draws_off: bool,
    /// Which of its faction's Honor or Resonance powers it uses.
    pub powers: Powers,
    /// Answers a raid on its buildings with enough of its army to beat it,
    /// while the rest carries on with its attack; without it any raid
    /// brings the whole army home.
    pub guards: bool,
    /// Points its towers together and locks its gates in an attack.
    pub keeps_watch: bool,
    /// The Choir: puts Resonators where their chords cover its seeps.
    pub chords: bool,
    /// Studies (docs/51-research.md) what suits its army.
    pub studies: bool,
    /// Reckons with the towers about a battle: where its line stands, and
    /// how the fight will go.
    pub minds_towers: bool,
    /// How near enemy fighters come to its workers before it sends them to
    /// safety, in tiles (0: it leaves them to it).
    pub shelter_from: u8,
    /// Trains towards what does well against the enemy army it has seen.
    pub counters: bool,
    /// How soon it takes its first expansion, percent of the time its
    /// greed sets; `None` never expands until its seeps run low.
    pub expand_percent: Option<u8>,
    /// How it sends a scout to look at its enemies.
    pub scouting: Scouting,
    /// Changes its opening to answer what its scout has seen of an
    /// enemy's build (docs/18-ai.md, "Difficulty": "counters what it
    /// scouts").
    pub adapts: bool,
    /// In a game of several rival sides, goes for the leader first, or
    /// one that attacked it, and leaves the others be.
    pub gangs_up: bool,
    /// Plans timing pushes: arms for a set time, then goes with
    /// everything.
    pub pushes: bool,
    /// Sends a small fast raiding party at the enemy's workers once its
    /// army is big enough to spare one.
    pub raids: bool,
    /// Clears creep camps its army can beat, for their loot and items
    /// (docs/47-the-reach-lives.md, stage 1).
    pub creeps: bool,
    /// What works it puts up (docs/26-fortifications.md, stage 8).
    pub fortifies: Fortify,
    /// What its opening changes while it lasts (docs/18-ai.md, "Steward"):
    /// the usual play outside one, see [`Strategy::opening`].
    pub early: Early,
}

/// The supply of the attack it sends at an enemy it has seen expand
/// early.
const PUNISH_WAVE: u8 = 16;

/// How long it keeps answering an enemy's early build, ticks: past it, the
/// usual rules.
pub const ANSWER_UNTIL: u32 = (8.0 * 60.0 * TICKS) as u32;

/// What works a level puts up against its enemies (see the Steward's
/// Engineer).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fortify {
    /// None at all.
    #[default]
    None,
    /// Field works only: a barricade at its rally point, and stakes there
    /// against riders and monsters.
    Field,
    /// Field works, a tower by its hall, and a wall with a gate (raised by
    /// the gate once it is rich).
    Town,
    /// All that, a second tower, moats, traps
    /// on the approach, dams, and a bridge when water cuts it off.
    Full,
}

impl Fortify {
    /// Whether it walls its town.
    pub fn walls(self) -> bool {
        matches!(self, Fortify::Town | Fortify::Full)
    }

    /// The towers it keeps by its hall at tick `now`, whatever its opening:
    /// a player who comes to raid it finds some defence.
    pub fn towers(self, now: u32) -> u8 {
        let due = |minute: u32| u8::from(now >= minute * 60 * gc_sim::TICKS_PER_SECOND);
        match self {
            Fortify::None | Fortify::Field => 0,
            Fortify::Town => due(6),
            Fortify::Full => due(5) + due(9),
        }
    }
}

/// Which of the powers its faction's meter pays for a level uses (the
/// Concord's contracts are every level's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Powers {
    /// None: its meter sits full.
    #[default]
    Never,
    /// Those that help its economy and its marches.
    Homely,
    /// Those that save an army in a battle too.
    All,
}

/// How a level scouts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scouting {
    /// Never sends a scout: it learns what its army runs into.
    #[default]
    Never,
    /// Sends one early look at the enemy starts and the frontier sites,
    /// then stops.
    Early,
    /// Keeps a scout out all game, looking where it knows least.
    Always,
}

/// The early-game rules an opening sets, for its first minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Early {
    /// Workers it has before its first production building.
    pub workers_first: u8,
    /// Production buildings it puts up whatever its worker count, and
    /// while it is arming.
    pub producers: u8,
    /// Most workers it keeps.
    pub worker_cap: Option<u8>,
    /// Tick from which it expands, its seeps full or not.
    pub expand_at: Option<u32>,
    /// Defence towers it puts up by its hall.
    pub towers: u8,
    /// Supply its first attack sets out with.
    pub first_wave: Option<u8>,
}

impl Early {
    /// The usual play: six workers before production, nothing else.
    pub const USUAL: Early = Early {
        workers_first: 6,
        producers: 0,
        worker_cap: None,
        expand_at: None,
        towers: 0,
        first_wave: None,
    };
}

impl Strategy {
    /// The tick from which it expands once its seeps are full: greedy
    /// minds sooner, after 2.5 to 5 minutes at the usual pace.
    pub fn expand_after(&self, greed: u8) -> u32 {
        let Some(percent) = self.expand_percent else {
            return u32::MAX;
        };
        let seconds = 300.0 - 150.0 * f32::from(greed) / 100.0;
        (seconds * f32::from(percent) / 100.0 * TICKS) as u32
    }

    /// This plan with `opening`'s early rules, while it lasts.
    pub fn opening(self, opening: Option<&Opening>) -> Strategy {
        let Some(o) = opening else { return self };
        Strategy {
            early: Early {
                workers_first: o.workers_first,
                producers: o.producers,
                worker_cap: o.worker_cap,
                expand_at: o.expand_at.map(|m| (f32::from(m) * 60.0 * TICKS) as u32),
                towers: o.towers,
                first_wave: o.first_wave,
            },
            ..self
        }
    }

    /// This plan answering `read`, an enemy's early build its scout saw
    /// at tick `since`: towers and production against a coming attack, an
    /// early attack against a fast expansion, an expansion of its own
    /// against towers.
    pub fn answer(self, read: Option<Read>, since: u32) -> Strategy {
        let mut early = self.early;
        match read {
            None => return self,
            Some(Read::Rush) => {
                early.towers = early.towers.max(1);
                early.producers = early.producers.max(2);
                early.expand_at = None;
                early.first_wave = None;
            }
            Some(Read::Greedy) => {
                early.producers = early.producers.max(2);
                early.expand_at = None;
                early.first_wave =
                    Some(early.first_wave.map_or(PUNISH_WAVE, |w| w.min(PUNISH_WAVE)));
            }
            Some(Read::Walls) => {
                early.expand_at = Some(early.expand_at.map_or(since, |t| t.min(since)));
                early.first_wave = None;
            }
        }
        Strategy { early, ..self }
    }

    pub fn of(level: Difficulty) -> Strategy {
        match level {
            Difficulty::Recruit => Strategy {
                marrow_enough: 600,
                reckons: false,
                workers_percent: 60,
                producers_per_tier: 1,
                pace: Pace::of(level),
                weighs_odds: false,
                draws_off: false,
                powers: Powers::Never,
                keeps_watch: false,
                chords: false,
                studies: false,
                minds_towers: false,
                shelter_from: 0,
                guards: false,
                counters: false,
                expand_percent: None,
                scouting: Scouting::Never,
                adapts: false,
                gangs_up: false,
                pushes: false,
                raids: false,
                creeps: false,
                fortifies: Fortify::None,
                early: Early::USUAL,
            },
            Difficulty::Veteran => Strategy {
                marrow_enough: 600,
                reckons: false,
                workers_percent: 70,
                producers_per_tier: 2,
                pace: Pace::of(level),
                weighs_odds: true,
                draws_off: true,
                powers: Powers::Homely,
                keeps_watch: false,
                chords: true,
                studies: true,
                minds_towers: true,
                shelter_from: 7,
                guards: false,
                counters: false,
                expand_percent: Some(100),
                scouting: Scouting::Early,
                adapts: false,
                gangs_up: false,
                pushes: false,
                raids: false,
                creeps: true,
                fortifies: Fortify::Town,
                early: Early::USUAL,
            },
            Difficulty::General => Strategy {
                marrow_enough: 600,
                reckons: false,
                workers_percent: 77,
                producers_per_tier: 2,
                pace: Pace::of(level),
                weighs_odds: true,
                draws_off: true,
                powers: Powers::All,
                keeps_watch: true,
                chords: true,
                studies: true,
                minds_towers: true,
                shelter_from: 13,
                guards: true,
                counters: true,
                expand_percent: Some(100),
                scouting: Scouting::Always,
                adapts: true,
                gangs_up: true,
                pushes: false,
                raids: false,
                creeps: true,
                fortifies: Fortify::Full,
                early: Early::USUAL,
            },
            Difficulty::Warlord => Strategy {
                marrow_enough: 300,
                reckons: true,
                workers_percent: 85,
                producers_per_tier: 3,
                pace: Pace::of(level),
                weighs_odds: true,
                draws_off: true,
                powers: Powers::All,
                keeps_watch: true,
                chords: true,
                studies: true,
                minds_towers: true,
                shelter_from: 13,
                guards: true,
                counters: true,
                expand_percent: Some(70),
                scouting: Scouting::Always,
                adapts: true,
                gangs_up: true,
                pushes: true,
                raids: true,
                creeps: true,
                fortifies: Fortify::Full,
                early: Early::USUAL,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_answers_a_rush_with_towers_and_a_fast_expansion_with_an_attack() {
        let plan = Strategy::of(Difficulty::General);
        assert_eq!(plan.answer(None, 100), plan);
        let rush = plan.answer(Some(Read::Rush), 100).early;
        assert!(rush.towers >= 1 && rush.producers >= 2 && rush.expand_at.is_none());
        let greedy = plan.answer(Some(Read::Greedy), 100).early;
        assert_eq!(greedy.first_wave, Some(PUNISH_WAVE));
        let walls = plan.answer(Some(Read::Walls), 100).early;
        assert_eq!(walls.expand_at, Some(100));
        // An opening's own early expansion stays if it is sooner.
        let mut early = plan;
        early.early.expand_at = Some(50);
        assert_eq!(
            early.answer(Some(Read::Walls), 100).early.expand_at,
            Some(50)
        );
    }
}
