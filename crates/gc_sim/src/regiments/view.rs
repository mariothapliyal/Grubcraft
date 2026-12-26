//! A regiment as the screen and the computer players see it.

use gc_fixed::{Angle, Fx, FxVec2};

use crate::morale::MoraleState;
use crate::regiments::{RegimentHandle, Regiments};
use crate::reinforce::Refill;
use crate::{Formation, PlayerId, UnitId, formation, morale};

/// Read-only snapshot of one regiment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegimentView {
    pub handle: RegimentHandle,
    pub owner: PlayerId,
    /// Its band (a hamlet's garrison), or 0 (see
    /// [`crate::stances::Stances::fights`]).
    pub band: u8,
    pub unit: UnitId,
    /// Centre of the block.
    pub position: FxVec2,
    pub facing: Angle,
    /// Soldiers per rank.
    pub files: u16,
    /// Soldiers per rank it was given: more than `files` while it is
    /// squeezed into a column through tight ground.
    pub frontage: u16,
    /// How closely the soldiers stand.
    pub formation: Formation,
    /// Soldiers still standing.
    pub models: u16,
    /// Walking or turning to an ordered facing (not stepping aside to make
    /// way and back: see `made_way`).
    pub moving: bool,
    /// Not marching: standing, turning or fighting. Formation discipline
    /// goes by this, not `moving` (see [`Regiments::still`]).
    pub still: bool,
    /// Fighting in melee.
    pub engaged: bool,
    /// Ticks of charge bonus left: it hit home at speed within the last
    /// few seconds.
    pub charge: u16,
    /// That charge's bonus, percent: its unit's own, scaled by how fast it
    /// hit home (or for braced spears, the charge they turned back).
    pub charge_bonus: u8,
    pub morale: MoraleState,
    /// Morale in points (0 to 100); meaningless for regiments that never rout.
    pub morale_points: u8,
    /// What it fights with of its side's research.
    pub lore: crate::research::Lore,
    /// Its breaking point as it stands (lowered while its general is near):
    /// the percent of its full hit points it must be down to before it can
    /// rout or waver (100 for non-fighters such as Caravans, whose nerve
    /// is low by design, and for regiments that never rout at all).
    pub break_at: u8,
    /// Its veteran rank, 0 to 3, from its kills (see [`crate::veterancy`]).
    pub rank: u8,
    /// Out of order from pushing through friends: ticks left until it has
    /// re-formed, from [`DISORDER_TICKS`](crate::combat::DISORDER_TICKS)
    /// (full disorder) down to 0 (in order).
    pub disorder: u8,
    /// How far its ranks have closed up on a bridge or in a gate (see
    /// [`RegimentView::rank_spacing`]).
    pub closed: u8,
    /// Losing its melee and being driven back (see
    /// [`Combat::push_lines`](crate::combat::Combat::push_lines)), or
    /// pinned where it can't give ground.
    pub giving_ground: bool,
    /// Spears or pikes set against a charge (see [`Regiments::brace`]).
    pub braced: bool,
    /// Standing fast on a Hold order (see [`Regiments::hold`]).
    pub hold: bool,
    /// Keeping away from melee (see [`Regiments::set_skirmish`]), and
    /// stepping back from it just now.
    pub skirmish: bool,
    pub stepping_back: bool,
    /// Stepped aside to make way for friends marching through, where it
    /// stood before (see `Combat::make_way`): it steps back once they are by.
    pub made_way: Option<FxVec2>,
    /// Running (see [`Regiments::run`]), or winded after a run.
    pub running: bool,
    pub winded: bool,
    /// Torches lit (see [`Command::Torches`](crate::Command::Torches)):
    /// they burn only in the dark.
    pub torches: bool,
    /// Pulling out of a fight in good order (see [`Regiments::fall_back`]).
    pub falling_back: bool,
    /// Ticks left of being driven back by a charge that ploughed into its
    /// ranks (a few at a time, renewed while the charge's men shove its men
    /// back, see [`crate::bodies`]).
    pub ploughed: u8,
    /// The charger that ploughed in, while it does.
    pub ploughed_by: Option<RegimentHandle>,
    /// The slot its side's general stands in, if he rides with it and
    /// stands (see [`crate::generals`]).
    pub general: Option<u8>,
    /// Standing on a wall's walkway (see [`crate::manning`]; its soldiers
    /// stand on the tiles [`crate::World::wall_tiles`] names).
    pub on_wall: bool,
    /// Inside its own walled town at the last survey (see [`crate::towns`]).
    pub in_town: bool,
    /// On a wall at the head of a ladder, fighting its way onto it.
    pub climber: bool,
    /// Slowed by a Choir Singing Wall it struck (see [`crate::twists`]).
    pub sung: bool,
    /// Coats of acid eating its melee defence, and whether spores spoil its
    /// aim (see [`crate::tricks`]).
    pub acid: u8,
    pub spored: bool,
    /// Dug in or rooted where it stands (see [`crate::tricks`]).
    pub dug_in: bool,
    /// Its armour rings from a Sonic Pulse: less defence for a while.
    pub rung: bool,
    /// On an attack-move (see [`crate::orders`]).
    pub hunting: bool,
    /// On an attack-move and turned aside to fight what it met.
    pub diverted: bool,
    /// How many times it has faced about, counting round (see
    /// [`super::ABOUT_FACE_TICKS`]): when it changes, its men's places have turned
    /// round with the block.
    pub abouts: u8,
    /// Orders queued behind the current one ([`Regiments::queued`] has them).
    pub queued: u8,
}

/// What a regiment is doing and why, as the screen shows it (see
/// [`Regiments::feedback`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Feedback {
    /// What it is doing.
    pub doing: Doing,
    /// What is holding it up, if anything.
    pub waiting: Option<Waiting>,
    /// Why its nerve is going: [`morale`]'s `WHY_` bits (flanked, rear,
    /// outnumbered, ally broke nearby and so on). Shown while it wavers or
    /// runs.
    pub why: u16,
}

/// What a regiment is doing, as the screen shows it (docs/29, "Clear orders
/// and feedback"). Derived from its state each time it is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Standing where it was put, no order left.
    Holding,
    /// Walking to an ordered spot.
    Marching,
    /// Walking with a march power driving it faster.
    ForcedMarch,
    /// Going for an ordered enemy.
    Attacking,
    /// On an attack-move: marching, fighting whatever it meets on the way.
    Advancing,
    /// In melee.
    Fighting,
    /// Spears set against a charge.
    Braced,
    /// Pulling out of a fight in good order.
    FallingBack,
    /// Routing or shattered: not taking orders.
    Running,
    /// Standing fast on a Hold order.
    StandingFast,
    /// A skirmisher stepping back from melee.
    Skirmishing,
    /// Marching or going for an enemy at the run.
    AtTheRun,
}

/// What is holding a regiment up, as the screen shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// Driven back against something with nowhere to give ground.
    Pinned,
    /// Losing its melee and giving ground.
    DrivenBack,
    /// Out of order (pushed through friends, ploughed, tripped by a trap or
    /// a flood) and re-forming its ranks.
    Reforming,
    /// Squeezed into a column through tight ground.
    FilingThrough,
    /// Held fast by a trap.
    Trapped,
    /// In a cocoon, becoming its evolved form (see [`crate::evolve`]),
    /// with these ticks left.
    Cocooned(u16),
    /// Out of breath after a run: slower, with weaker blows.
    Winded,
    /// Taking on new soldiers near its side's reinforcement points (see
    /// [`crate::reinforce`]).
    Reinforcing,
    /// Near them, but its owner can't pay for the next soldier.
    ShortToReinforce,
}

impl RegimentView {
    /// The room between its ranks now, `spacing` as it marches: less while
    /// it is closed up to go over a bridge or through a gate.
    pub fn rank_spacing(&self, spacing: Fx) -> Fx {
        crate::passages::close_up(spacing, self.closed)
    }

    pub fn ranks(&self) -> u16 {
        formation::ranks(self.files, self.models)
    }
}

impl Regiments {
    pub(super) fn view(&self, i: usize) -> RegimentView {
        let plan = self.plan(i);
        RegimentView {
            handle: RegimentHandle {
                index: i as u32,
                generation: self.generation[i],
            },
            owner: self.owner[i],
            band: self.band[i],
            unit: self.unit[i],
            position: self.position[i],
            facing: self.facing[i],
            files: self.files[i],
            frontage: self.frontage[i].clamp(1, self.models[i].max(1)),
            formation: self.formation[i],
            models: self.models[i],
            moving: self.target[i].is_some() || self.target_facing[i].is_some(),
            still: self.still(i),
            engaged: self.engaged[i].is_some(),
            charge: self.charge[i],
            charge_bonus: self.charge_bonus[i],
            morale: self.morale_state[i],
            lore: self.lore_of(i),
            morale_points: (self.morale[i].max(0) / morale::SCALE) as u8,
            break_at: morale::break_at_now(self, i),
            rank: crate::veterancy::rank_of(self, i),
            disorder: self.disorder[i],
            closed: self.closed[i],
            giving_ground: self.driven_pace(i) > 0 && self.engaged[i].is_some(),
            ploughed: if self.plougher(i).is_some() {
                self.ploughed[i]
            } else {
                0
            },
            ploughed_by: self.plougher(i).map(|k| self.handle(k)),
            general: self.general[i],
            braced: self.braced[i],
            hold: self.hold[i],
            skirmish: self.skirmish[i],
            stepping_back: self.backing[i] > 0,
            made_way: self.home[i],
            running: self.stride[i].running(),
            winded: self.stride[i].winded(),
            torches: self.torches[i],
            falling_back: self.falling_back[i] > 0,
            on_wall: self.on_wall[i],
            in_town: self.in_town[i],
            climber: self.climber[i],
            sung: self.sung_left[i] > 0,
            acid: if self.acid_left[i] > 0 {
                self.acid[i]
            } else {
                0
            },
            spored: self.spores_left[i] > 0,
            dug_in: self.dug_in(i),
            rung: self.rung_left[i] > 0,
            hunting: plan.hunt.is_some(),
            diverted: plan.diverted,
            abouts: self.abouts[i],
            queued: plan.queue.len() as u8,
        }
    }

    /// What regiment `h` is doing, what holds it up and why its nerve is
    /// going, for the screen (docs/29, "Clear orders and feedback"). Kept
    /// out of [`RegimentView`] so the sim's and the AI's many reads of it
    /// don't pay for it.
    pub fn feedback(&self, h: RegimentHandle) -> Option<Feedback> {
        let i = self.resolve(h)?;
        Some(Feedback {
            doing: self.doing(i),
            waiting: self.waiting(i),
            why: self.why[i],
        })
    }

    /// The enemy regiment `h` is fighting in melee, or failing that the
    /// one it is ordered or has turned to attack.
    pub fn foe_of(&self, h: RegimentHandle) -> Option<RegimentHandle> {
        let i = self.resolve(h)?;
        self.engaged[i].or(self.attack_target[i])
    }

    /// What regiment `i` is doing, for the screen.
    fn doing(&self, i: usize) -> Doing {
        if self.morale_state[i].broken() {
            Doing::Running
        } else if self.falling_back[i] > 0 {
            Doing::FallingBack
        } else if self.backing[i] > 0 {
            Doing::Skirmishing
        } else if self.engaged[i].is_some() {
            Doing::Fighting
        } else if !self.idle(i) && self.stride[i].running() {
            Doing::AtTheRun
        } else if self.attack_target[i].is_some() {
            Doing::Attacking
        } else if self.plan(i).hunt.is_some() {
            Doing::Advancing
        } else if self.braced[i] {
            Doing::Braced
        } else if self.hold[i] {
            Doing::StandingFast
        } else if self.target[i].is_some() && self.march_left[i] > 0 {
            Doing::ForcedMarch
        } else if self.target[i].is_some() {
            Doing::Marching
        } else {
            Doing::Holding
        }
    }

    /// What is holding regiment `i` up, if anything, for the screen.
    fn waiting(&self, i: usize) -> Option<Waiting> {
        if self.morale_state[i].broken() {
            None
        } else if self.cocoon_left[i] > 0 {
            Some(Waiting::Cocooned(self.cocoon_left[i]))
        } else if self.trapped_left[i] > 0 {
            Some(Waiting::Trapped)
        } else if self.engaged[i].is_some() && self.why[i] & morale::WHY_PINNED != 0 {
            Some(Waiting::Pinned)
        } else if self.engaged[i].is_some() && self.driven_pace(i) > 0 {
            Some(Waiting::DrivenBack)
        } else if self.target[i].is_some() && self.disorder[i] > 0 {
            Some(Waiting::Reforming)
        } else if self.target[i].is_some() && self.narrowed(i) {
            Some(Waiting::FilingThrough)
        } else if self.stride[i].winded() {
            Some(Waiting::Winded)
        } else {
            match self.refill[i] {
                Refill::Short => Some(Waiting::ShortToReinforce),
                Refill::Counting(_) => Some(Waiting::Reinforcing),
                Refill::Idle => None,
            }
        }
    }
}
