mod marching;
mod men;
mod ordering;
mod view;

use alloc::vec;
use alloc::vec::Vec;

use gc_fixed::{Angle, Fx, FxVec2};

use crate::bodies::Body;
use crate::formation::MAX_MODELS;
use crate::morale::{self, MoraleState};
use crate::nav;
use crate::orders::{NO_PLAN, Plan, PlanIndex, Plans};
use crate::reinforce::Refill;
use crate::state::{State, packed_state};
use crate::{Formation, PlayerId, Stances, StateHasher, TICKS_PER_SECOND, UnitId, UnitStats};

pub use view::{Doing, Feedback, RegimentView, Waiting};

/// Generational handle to a regiment. Stale handles (to a slot that has since
/// been freed and reused) are detected and rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RegimentHandle {
    pub index: u32,
    pub generation: u16,
}

/// A move order for one regiment, already validated by [`crate::World`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub target: FxVec2,
    /// Facing on arrival; `None` keeps the direction of travel.
    pub facing: Option<Angle>,
    /// New number of files (frontage in soldiers); 0 keeps the current one.
    pub files: u16,
    /// Tiles per second; zero or negative means the regiment's own speed.
    pub pace: Fx,
}

/// Where a regiment is in its rhythm of melee blows (see `Combat`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Strike {
    /// Strikes on its turn, once a second.
    #[default]
    Turn,
    /// Spears or pikes that have just met their foe: strike this tick.
    Early,
    /// Struck early, so it sits out its next turn: long weapons strike
    /// sooner, never more often.
    Rest,
}

/// Ticks a block stands while it faces about.
pub const ABOUT_FACE_TICKS: u8 = 6;

/// An order with an explicit facing that ends within this distance is done as
/// a shuffle: the block turns toward its final facing and steps there
/// instead of wheeling round to face the way it walks (see
/// [`marching::drilled_pace`]). An order with no facing given to a block standing
/// this near keeps the facing it has (see [`Regiments::order`]).
const SHUFFLE_DISTANCE: Fx = Fx::from_int(4);

/// How fast a block sidesteps, out of its pace: into a small move's place
/// (see [`marching::drilled_pace`]) and out of friends' way (see `Combat::make_way`).
pub(crate) const SIDESTEP_PERCENT: i64 = 75;
/// A marching regiment that friends (keeping their spacing, or crowding)
/// have kept from getting on for this long marches through them for as
/// long again, so no tangle of blocks at a gap holds anyone for good.
const UNSTICK_TICKS: u8 = 2 * crate::TICKS_PER_SECOND as u8;
/// The byte a [`Stuck::Through`] is written as, from here up: this plus
/// its ticks left.
const GHOST: u8 = 200;

/// How far friends have kept a marching regiment from getting on (see
/// [`UNSTICK_TICKS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stuck {
    /// Getting on, or not marching.
    Free,
    /// Kept back by friends for this many ticks running (1 up to one
    /// short of `UNSTICK_TICKS`; a snapshot may hold up to `GHOST - 1`).
    Kept(u8),
    /// Marching on through its friends, for this many ticks after this
    /// one: it starts at `UNSTICK_TICKS`, and still marches through at 0,
    /// so it does for one tick more than it was kept back.
    Through(u8),
}

impl Stuck {
    /// Whether it marches on through its friends this tick.
    fn through(self) -> bool {
        matches!(self, Stuck::Through(_))
    }

    /// A tick marching through goes by: once its last one is done it is
    /// free again.
    fn step_through(&mut self) {
        debug_assert!(self.through(), "not marching through");
        *self = match *self {
            Stuck::Through(left) if left > 0 => Stuck::Through(left - 1),
            _ => Stuck::Free,
        };
    }

    /// Another tick kept back by friends: once it has been for
    /// `UNSTICK_TICKS`, it marches through them for as long.
    fn kept_back(&mut self) {
        debug_assert!(!self.through(), "marching through already");
        let kept = match *self {
            Stuck::Kept(ticks) => ticks + 1,
            _ => 1,
        };
        *self = if kept >= UNSTICK_TICKS {
            Stuck::Through(UNSTICK_TICKS)
        } else {
            Stuck::Kept(kept)
        };
    }

    /// The one byte it is hashed and written as: 0 free, the ticks kept
    /// back, or [`GHOST`] plus the ticks left marching through.
    fn byte(self) -> u8 {
        match self {
            Stuck::Free => 0,
            Stuck::Kept(ticks) => ticks,
            Stuck::Through(left) => GHOST + left,
        }
    }
}

packed_state!(Stuck: u8, Stuck::byte, |byte| Some(match byte {
    0 => Stuck::Free,
    ticks @ 1..GHOST => Stuck::Kept(ticks),
    byte => Stuck::Through(byte - GHOST),
}));
/// The parts of [`Regiments::keep`]: ticks to the next look, and three
/// flags.
const KEEP_APART: u8 = 0x1F;
const KEEP_PLACE: u8 = 0x20;
const KEEP_STEPPED: u8 = 0x40;
const KEEP_CROWDED: u8 = 0x80;

/// Percent of the pace a held regiment gives ground at (see
/// [`Regiments::hold`]); a charge that ploughs in still drives it at full.
pub const HOLD_DRIVEN_PERCENT: u8 = 50;
/// A run: percent of its pace, and longest, in ticks (8 seconds).
pub const RUN_PERCENT: i64 = 150;
pub const RUN_TICKS: u8 = 8 * TICKS_PER_SECOND as u8;
/// Winded after a run: ticks (10 seconds), and percent of its pace and of
/// its melee blows.
pub const WINDED_TICKS: u8 = 10 * TICKS_PER_SECOND as u8;
pub const WINDED_PACE_PERCENT: i64 = 70;
pub const WINDED_BLOW_PERCENT: u64 = 85;

/// A regiment's breath (see [`Regiments::run`]): fresh, running, or
/// winded after a run, with the ticks left of either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stride {
    /// Neither running nor winded.
    Fresh,
    /// Running, with this many ticks left (1 up to [`RUN_TICKS`]).
    Running(u8),
    /// Winded, with this many ticks left (1 up to [`WINDED_TICKS`]).
    Winded(u8),
}

impl Stride {
    pub(crate) fn running(self) -> bool {
        matches!(self, Stride::Running(_))
    }

    pub(crate) fn winded(self) -> bool {
        matches!(self, Stride::Winded(_))
    }

    /// A run starts: only a fresh regiment runs.
    fn start(&mut self) {
        debug_assert_eq!(*self, Stride::Fresh, "out of breath already");
        *self = Stride::Running(RUN_TICKS);
    }

    /// The run ends, if it is running: it is winded from now.
    fn end(&mut self) {
        if self.running() {
            *self = Stride::Winded(WINDED_TICKS);
        }
    }

    /// A tick goes by. Winded, it gets its breath back a tick. Running, it
    /// runs on a tick, or (on its last tick, or when `stop` says so) ends
    /// the run and is winded for all of [`WINDED_TICKS`] from the next.
    fn wear(&mut self, stop: impl FnOnce() -> bool) {
        *self = match *self {
            Stride::Fresh => Stride::Fresh,
            Stride::Winded(left) if left > 1 => Stride::Winded(left - 1),
            Stride::Winded(_) => Stride::Fresh,
            Stride::Running(left) if left == 1 || stop() => Stride::Winded(WINDED_TICKS),
            Stride::Running(left) => Stride::Running(left - 1),
        };
    }

    /// The two bytes it is hashed and written as: the run's ticks left,
    /// then the winding's.
    fn bytes(self) -> [u8; 2] {
        match self {
            Stride::Fresh => [0, 0],
            Stride::Running(left) => [left, 0],
            Stride::Winded(left) => [0, left],
        }
    }
}

packed_state!(Stride: [u8; 2], Stride::bytes, |bytes| match bytes {
    [0, 0] => Some(Stride::Fresh),
    [run, 0] => Some(Stride::Running(run)),
    [0, winded] => Some(Stride::Winded(winded)),
    _ => None,
});

/// Declares [`Regiments`] from one list of its per-regiment fields, each
/// with the value a free slot holds, and from that list alone makes the
/// pool, resets a slot and hashes it, so no field can be left out of any of
/// them (review fix R2/T6).
macro_rules! regiment_fields {
    ($($(#[$doc:meta])* $name:ident: $ty:ty = $free:expr,)*) => {
        /// Structure-of-arrays pool of regiments with a fixed capacity.
        ///
        /// Every array is allocated to full capacity up front; spawning and
        /// freeing only flip flags and push/pop a free list that never grows
        /// past capacity. A new per-regiment field goes in the list given to
        /// `regiment_fields!`.
        #[derive(Clone)]
        pub struct Regiments {
            /// Morale tenths added to (or taken from) the ceiling of every
            /// regiment of each party for the rest of the battle, by its
            /// side's champion winning or losing (see [`crate::champions`]).
            /// By party id.
            pub(crate) party_morale: Vec<i16>,
            /// What each unit type weighs on the ground (see
            /// [`nav::Load`]), by unit id: the match's own, not state.
            pub(crate) loads: alloc::sync::Arc<[nav::Load]>,
            pub(crate) alive: Vec<bool>,
            pub(crate) generation: Vec<u16>,
            /// Hit points per soldier, `MAX_MODELS` per regiment, by
            /// formation slot (slot `k` is rank `k / files`, file
            /// `k % files`; rank 0 is the front).
            pub(crate) hp: Vec<u16>,
            /// Each man's body, `MAX_MODELS` per regiment by formation slot
            /// as `hp`: how far off his slot he stands while the regiment
            /// is awake (see [`crate::bodies`]); all zero while it sleeps.
            pub(crate) men: Vec<Body>,
            /// Each slot's entry in `plans`, or [`NO_PLAN`]: its queued
            /// orders and attack-move (see [`crate::orders`]).
            plan: Vec<PlanIndex>,
            plans: Plans,
            /// Why its nerve is going: `morale::WHY_` bits, for the screen
            /// only. Nothing in the sim reads it, so it is kept out of the
            /// hash.
            pub(crate) why: Vec<u16>,
            /// The brigade steering it (see [`crate::brigades`]), as a
            /// tag, or 0; with [`crate::brigades::IN_STEP`] set while it
            /// is at its place in it. Set by its brigade each tick it
            /// marches and hashed with it (see `Brigades::hash_into`), not
            /// with the regiment: a match without brigades hashes as it
            /// did before there were any. An order to move, attack or
            /// fall back clears it: the pace is that order's from then,
            /// not its brigade's.
            pub(crate) step_with: Vec<u8>,
            /// The fewest files a brigade lets it narrow to in tight
            /// ground (see [`Regiments::squeeze`]), or 0 for no say; set
            /// each tick like `step_with`.
            pub(crate) files_floor: Vec<u16>,
            /// How far along its brigade's way it is, in tiles (see
            /// [`Regiments::leaves_be`]); set each tick like `step_with`.
            pub(crate) step_arc: Vec<Fx>,
            $($(#[$doc])* pub(crate) $name: Vec<$ty>,)*
            /// Free slot indices, popped from the back. Initialised so slot
            /// 0 is used first.
            pub(crate) free: Vec<u32>,
        }

        impl Regiments {
    /// Whether slot `i` holds a regiment that can stand its ground: alive,
    /// with soldiers, not broken.
    pub(crate) fn fit(&self, i: usize) -> bool {
        self.alive[i] && self.models[i] > 0 && !self.morale_state[i].broken()
    }

            pub(crate) fn with_capacity(capacity: u32) -> Regiments {
                let n = capacity as usize;
                Regiments {
                    party_morale: vec![0; PlayerId::MAX as usize + 1],
                    loads: alloc::sync::Arc::from([]),
                    alive: vec![false; n],
                    generation: vec![0; n],
                    hp: vec![0; n * MAX_MODELS as usize],
                    men: vec![Body::default(); n * MAX_MODELS as usize],
                    plan: vec![NO_PLAN; n],
                    plans: Plans::with_capacity(n),
                    why: vec![0; n],
                    step_with: vec![0; n],
                    files_floor: vec![0; n],
                    step_arc: vec![Fx::ZERO; n],
                    $($name: vec![$free; n],)*
                    free: (0..capacity).rev().collect(),
                }
            }

            /// Slot `i` as a free slot holds it (its handle aside).
            fn reset_slot(&mut self, i: usize) {
                self.hp[i * MAX_MODELS as usize..][..MAX_MODELS as usize].fill(0);
                self.men[i * MAX_MODELS as usize..][..MAX_MODELS as usize].fill(Body::default());
                self.plans.release(&mut self.plan[i]);
                self.why[i] = 0;
                self.step_with[i] = 0;
                self.files_floor[i] = 0;
                self.step_arc[i] = Fx::ZERO;
                $(self.$name[i] = $free;)*
            }

            /// Slot `i`'s fields (its handle aside), into the state hash:
            /// the soldiers still standing's hit points, then every listed
            /// field.
            pub(crate) fn hash_fields(&self, i: usize, h: &mut StateHasher) {
                let m = MAX_MODELS as usize;
                for hp in &self.hp[i * m..][..self.models[i] as usize] {
                    hp.hash(h);
                }
                if self.awake[i] > 0 {
                    for b in &self.men[i * m..][..self.models[i] as usize] {
                        for v in [b.dx, b.dy, b.vx, b.vy] {
                            v.hash(h);
                        }
                        b.from.hash(h);
                    }
                }
                self.plan(i).hash(h);
                $(self.$name[i].hash(h);)*
            }

            /// The listed fields' names, in order.
            #[cfg(test)]
            const FIELDS: &[&str] = &[$(stringify!($name)),*];

            /// Change the `field`th listed field of slot `i` to some other
            /// value.
            #[cfg(test)]
            fn change(&mut self, i: usize, field: usize) {
                let mut k = 0;
                $(
                    if k == field {
                        self.$name[i] = crate::state::codec::other(self.$name[i]);
                    }
                    k += 1;
                )*
                let _ = k;
            }
        }
    };
}

regiment_fields! {
    owner: PlayerId = 0,
    /// Its band (a hamlet's garrison, see [`crate::stances::Stances::fights`]),
    /// or 0 for none: a world regiment without one fights every player.
    band: u8 = 0,
    unit: UnitId = 0,
    /// Centre of the block.
    position: FxVec2 = FxVec2::ZERO,
    /// Where its centre stood at the start of this tick, so archers can
    /// lead it (see `Combat::loose`).
    was_at: FxVec2 = FxVec2::ZERO,
    facing: Angle = Angle::ZERO,
    /// Soldiers per rank.
    files: u16 = 0,
    /// The frontage it was given (soldiers per rank): `files` is narrower
    /// while it squeezes through ground too tight for its block (see
    /// [`Regiments::squeeze`]).
    frontage: u16 = 0,
    /// Ticks until it re-forms by another file, squeezing or widening.
    reform: u8 = 0,
    /// How far its column still grows forward after narrowing, in
    /// sixteenths of a tile (see [`Regiments::squeeze`]): added to its
    /// next steps.
    grow: u8 = 0,
    /// The spot its order sent it to, while it [`Regiments::seeks_place`]:
    /// its target is that spot or a place of its own beside it (see
    /// `Combat::own_place`).
    spot: FxVec2 = FxVec2::ZERO,
    /// How closely the soldiers stand.
    formation: Formation = Formation::Line,
    /// Soldiers still standing.
    models: u16 = 0,
    /// Full marching speed, tiles per tick.
    speed: Fx = Fx::ZERO,
    /// Turn rate, angle steps per tick.
    turn: u16 = 0,
    target: Option<FxVec2> = None,
    target_facing: Option<Angle> = None,
    /// Speed for the current order, tiles per tick.
    pace: Fx = Fx::ZERO,
    /// Enemy regiment this one was ordered to attack.
    attack_target: Option<RegimentHandle> = None,
    /// The enemy it is fighting in melee this tick (the nearest one in contact).
    engaged: Option<RegimentHandle> = None,
    /// Ticks of charge bonus left.
    charge: u16 = 0,
    /// That charge's bonus, percent: the unit's own, or for braced spears
    /// a charge turned back on its charger (see `Combat::before_move`).
    charge_bonus: u8 = 0,
    strike: Strike = Strike::Turn,
    /// Ticks until a ranged regiment can loose its next volley.
    reload: u16 = 0,
    /// Damage taken but not yet a whole hit point, in 1/256ths.
    damage_carry: u16 = 0,
    /// Soldiers at full strength (the unit's), for casualty fractions.
    full_models: u16 = 0,
    /// Morale in tenths of a point (see [`crate::morale`]), and what it means.
    morale: i16 = 0,
    morale_state: MoraleState = MoraleState::Steady,
    /// Its breaking point: the percent of its full hit points it must be
    /// down to before it can rout or waver (see [`crate::morale`]), rolled
    /// when it is raised.
    break_at: u8 = 0,
    /// Experience from kills (see [`crate::veterancy`]): the hit points of
    /// the enemy soldiers it has killed, in thousandths of its own full hit
    /// points.
    xp: u16 = 0,
    /// Soldiers lost, and flank (bit 0) or rear (bit 1) hits taken, since the
    /// regiment's last morale check.
    losses: u16 = 0,
    shock: u8 = 0,
    /// Hit points lost since the regiment's last morale check, wounds and
    /// deaths alike: what its nerve feels (see [`crate::morale`]).
    bled: u16 = 0,
    /// While routing: ticks spent with no enemy near.
    rout_clock: u16 = 0,
    /// Tick the regiment last broke and ran, plus one (0: never).
    last_rout: u32 = 0,
    /// Ticks spent waiting behind a friendly block in its way (see
    /// [`crate::combat::Combat::friend_in_the_way`]), counted RECHECK at a
    /// time at each look; 0 while marching freely.
    held: u16 = 0,
    /// Ticks before it looks for friends in its way again (see
    /// `Regiments::step_movement`): standing, while it waits behind one;
    /// marching, one after a look, or more while none holding their ground
    /// were near enough to reach sooner.
    clear: u8 = 0,
    /// How deep the block overlaps its friends, in tiles (see
    /// `Combat::crowding`).
    crowd: Fx = Fx::ZERO,
    /// How far friends have kept it from marching on (see [`Stuck`]).
    stuck: Stuck = Stuck::Free,
    /// Keeping its spacing, packed in a byte to save sim memory:
    /// [`KEEP_APART`] the ticks before it looks again for friends to keep
    /// its spacing from ([`marching::KEEP_EVERY`] apart, or longer with none near, see
    /// `Combat::keep_apart`); [`KEEP_STEPPED`] whether it marched on its
    /// last step, so friends behind can tell a block filing on ahead from
    /// one stopped in the way; [`KEEP_CROWDED`] whether it overlaps a
    /// friend past [`crate::combat::PUSHING`] (see `Combat::crowding`), so
    /// both fall out of order; [`KEEP_PLACE`] whether it marches to a spot
    /// it was sent to stand at, and takes a place of its own beside it if
    /// a friend has the spot (see `Combat::own_place`).
    keep: u8 = 0,
    /// The step aside it last found it needed, kept up between looks.
    aside: i16 = 0,
    /// Where it stood before it stepped aside to make way for friends
    /// marching through (see `Combat::make_way`): it steps back once they
    /// are by. None while it stands where it was put.
    home: Option<FxVec2> = None,
    /// Looks (see `Combat::make_way`) it has spent stepping back since the
    /// last friend marched by.
    way_wait: u8 = 0,
    /// On a small move (see `SHUFFLE_DISTANCE`): it steps at drilled pace
    /// (see [`marching::drilled_pace`]), not the half pace of the last steps into
    /// place at the end of a march.
    drill: bool = false,
    /// Ticks left until it is back in order (0: in order).
    disorder: u8 = 0,
    /// How far its ranks have closed up to go over a bridge or through a
    /// gate, 0 (as it marches) to [`crate::passages::CLOSED`].
    closed: u8 = 0,
    /// Ticks its men stay bodies pushed off their slots, 0 while it sleeps
    /// (see [`crate::bodies`]).
    awake: u8 = 0,
    /// The friend whose block it overlapped deepest when it last looked
    /// (every [`crate::bodies::LOOK_EVERY`] ticks): his men may push its
    /// men (see [`crate::bodies`]). For a broken regiment, within a tick,
    /// the enemy that has caught up with it.
    near_friend: Option<RegimentHandle> = None,
    /// How many men it had, and in how many files, when its men were last
    /// laid out (see [`crate::bodies`]): when either changes while it is
    /// awake, each man sets off from where he stood.
    laid_models: u16 = 0,
    laid_files: u16 = 0,
    /// Ticks left of the run-in of the charge it last hit home with: its
    /// men carry on into the foe's at the speed they hit home at, as heavy
    /// as they came, until the bodies they run into stop them (see
    /// [`crate::bodies`]).
    run_in: u8 = 0,
    /// How fast it hit home, in hundredths of a tile a second, and how
    /// heavy each of its men came on, in hundredths of a heft.
    run_speed: u16 = 0,
    run_weight: u16 = 0,
    /// Ticks it has stepped forward since it last halted or fought, up to
    /// [`crate::combat::RUN_UP_TICKS`]: only a run-up makes a charge.
    run_up: u8 = 0,
    /// Its real forward speed, smoothed over about the last second, in
    /// hundredths of a tile a second (see [`Regiments::step_movement`]):
    /// what a charge hits home with (see `combat::impact_percent`).
    momentum: u16 = 0,
    /// Ticks left standing while it faces about (see [`marching::ABOUT_FACE`]).
    about_left: u8 = 0,
    /// How many times it has faced about, counting round: the screen turns
    /// its men's places round when this changes.
    abouts: u8 = 0,
    /// Melee damage dealt and taken lately, in 1/256ths of a hit point
    /// weighted by the striker's mass: who is winning the exchange, for
    /// lines that push (see [`crate::Combat::push_lines`]). Both fade by an
    /// eighth each second.
    pressing: u32 = 0,
    pressed: u32 = 0,
    /// How fast it is giving ground, in percent of
    /// [`GIVE_GROUND`](crate::combat::GIVE_GROUND), from the exchange as it
    /// stood at its last blow.
    giving: u8 = 0,
    /// Ticks left of being driven back at full pace by a charge whose men
    /// shoved its men back off their slots (see [`crate::bodies`]),
    /// whatever the exchange says.
    ploughed: u8 = 0,
    /// The charger that ploughed into it.
    ploughed_by: Option<RegimentHandle> = None,
    /// Room along each side of its block (front, right flank, left flank,
    /// rear) taken by foes' strikers since its last turn, in quarters of a
    /// tile (up to 63): one striker per soldier's width of side (see
    /// `combat::strikers`). Kept narrow for the sim's memory budget.
    room_taken: [u8; 4] = [0; 4],
    /// Crowded out, under orders to attack: going round its foe to a less
    /// crowded side (see `combat::Round`).
    round: Option<core::num::NonZeroU8> = None,
    /// Turns in a row it was locked in one fight with nobody able to strike
    /// (no room on the foe's side, or only a corner touching) and free to
    /// go round (see `combat::crowded_out`); while going round, ticks spent
    /// on the way. Back to 0 in `Combat::before_move` when its fight is
    /// over or one begins after none, and whenever its going round ends (see
    /// [`Regiments::end_round`]), so no fight inherits the turns of
    /// another; turning from one foe to the next in the same press keeps
    /// them.
    crowded: u8 = 0,
    /// Spears or pikes set against a charge (see [`Regiments::brace`]):
    /// standing until given another order.
    braced: bool = false,
    /// Standing fast (see [`Regiments::hold`]) until given another order.
    hold: bool = false,
    /// Keeping away from melee (see [`Regiments::set_skirmish`]), until
    /// lifted.
    skirmish: bool = false,
    /// Ticks left of a skirmisher's step back (see
    /// [`crate::combat::Combat::skirmish`]); 0 when not stepping back.
    backing: u8 = 0,
    /// Running, or winded after a run, and for how long (see
    /// [`Regiments::run`]).
    stride: Stride = Stride::Fresh,
    /// In a column or a wedge, the frontage it was asked for (the width it
    /// stood at going in, or a line drawn for it since): it forms up that
    /// wide again on leaving. 0 for none, when the width it was raised
    /// with is used. On a wall, whatever its shape, also a line drawn for
    /// it up there, which it forms up at on coming down.
    width_kept: u16 = 0,
    /// Torches lit (see [`Regiments::light`]): they burn only in the dark.
    torches: bool = false,
    /// Ticks left of pulling out of a fight in good order (see
    /// [`Regiments::fall_back`]); 0 when not falling back. It starts at
    /// [`FALL_BACK_TICKS`](crate::combat::FALL_BACK_TICKS) for the tick the
    /// order lands, when its foes still hold it for their parting blow.
    falling_back: u16 = 0,
    /// A haste (see [`crate::powers`]): ticks left (0 for none), and how
    /// many percent faster it reloads, strikes and builds.
    haste_left: u16 = 0,
    haste: u8 = 0,
    /// Ticks left of a march (see [`crate::powers`]) and how many percent
    /// faster it goes.
    march_left: u16 = 0,
    march: u8 = 0,
    /// Ticks left that it can't rout (see [`crate::powers`]).
    steadfast_left: u16 = 0,
    /// Ticks left of a summoned regiment's life (see [`crate::powers`]);
    /// 0 for one that isn't summoned. It never routs while it lasts.
    summoned_left: u16 = 0,
    /// The slot its side's general stands in, if he leads it (see
    /// [`crate::generals`]). `None` once he has fallen.
    general: Option<u8> = None,
    /// The tick a general's speech stops lifting its morale ceiling (see
    /// [`crate::generals`]); 0 for none.
    heartened_until: u32 = 0,
    /// Led this tick by its side's general, near him (see
    /// [`crate::generals`]).
    led: bool = false,
    /// Standing in its own side's walled town, as of the last survey
    /// (see [`crate::towns`]).
    in_town: bool = false,
    /// Reinforcing (see [`crate::reinforce`]): counting the seconds it
    /// has stood quiet within reach of its side's reinforcement points
    /// since its last new soldier, or short while its owner can't pay for
    /// the next one.
    refill: Refill = Refill::Idle,
    /// Standing on a wall's walkway (see [`crate::manning`]): off the
    /// walking grid, out of reach of melee from the ground, and moved only
    /// by the wall.
    on_wall: bool = false,
    /// On a wall, fighting at the head of a ladder it climbed (see
    /// [`crate::manning`]): head on, a few wide, at a disadvantage.
    climber: bool = false,
    /// Came onto the wall over a docked siege tower (see
    /// [`crate::siege_kit`]): its ladder-head fight is wider and even.
    towered: bool = false,
    /// On a wall with loopholes (an Ember Castle Wall, see
    /// [`crate::twists`]): its shooters reload faster.
    loophole: bool = false,
    /// On a wall: what arrows at it do, in percent (see
    /// [`crate::breaches`]).
    wall_cover: u8 = crate::manning::WALL_COVER_PERCENT as u8,
    /// Ticks until the next stone may fall on it from an Ember Castle
    /// Wall it strikes (see [`crate::twists`]).
    stoned_left: u16 = 0,
    /// Ticks left of a Choir Singing Wall's slowing (see
    /// [`crate::twists`]): half as many blows on buildings, a slower walk.
    sung_left: u16 = 0,
    /// Ticks left of being held fast by a trap (see [`crate::traps`]): it
    /// can't move from where it stands.
    trapped_left: u16 = 0,
    /// Soldiers it lost since the Concord's Mausoleum Walls last counted
    /// the dead (see [`crate::twists`]); cleared every tick.
    deaths: u16 = 0,
    /// Ticks left in a Brood cocoon (see [`crate::evolve`]), 0 for none,
    /// and the unit type it comes out as.
    cocoon_left: u16 = 0,
    cocoon_into: UnitId = 0,
    /// Seconds an undead regiment has stood out of reach of its keepers
    /// since it last crumbled (see [`crate::tithe`]).
    crumble: u8 = 0,
    /// A hero's level (see [`crate::heroes`]); 0 for a regiment that
    /// isn't a hero.
    hero_level: u8 = 0,
    /// What a hero's level adds: hit points per model past its unit's, and
    /// melee and missile damage in percent of its unit's.
    hp_bonus: u16 = 0,
    melee_bonus: u16 = 0,
    missile_bonus: u16 = 0,
    /// A hero cutting its way out of a fight (see [`Regiments::break_out`]),
    /// while it falls back.
    breaking_out: bool = false,
    /// Inspired by a hero's ability (see [`crate::abilities`]): ticks
    /// left, melee attack added, percent faster reloading, and losing no
    /// morale to casualties.
    inspired_left: u16 = 0,
    inspired_attack: u8 = 0,
    inspired_reload: u8 = 0,
    unshaken: bool = false,
    /// Ticks left stunned by a hero's ability: held fast, striking and
    /// shooting nothing (see [`crate::abilities`]).
    stunned_left: u16 = 0,
    /// Ticks left taking no damage (Thousand Cuts).
    untouchable_left: u16 = 0,
    /// Volleys left of a Split Beam, and the percent more each deals.
    volleys_up: u8 = 0,
    volley_bonus: u8 = 0,
    /// Ticks left that acid eats its melee defence, and how many coats of it
    /// stick (see [`crate::tricks`]).
    acid_left: u16 = 0,
    acid: u8 = 0,
    /// Ticks left that spores spoil its aim.
    spores_left: u16 = 0,
    /// Ticks left that a pulse has it out of step, and ticks it has stood
    /// where it was put, digging in (see [`crate::tricks`]).
    rung_left: u16 = 0,
    dug: u8 = 0,
    /// Ticks until its ability is ready again (see [`crate::tricks`]).
    trick_wait: u16 = 0,
    /// Grub it has taken back from a building and not yet been paid, in
    /// [`crate::tricks::REPOSSESS_SCALE`]ths.
    repossessed: u16 = 0,
    /// What it fights with of its side's research, packed (see
    /// [`crate::research::Lore`]).
    lore: u16 = 0,
    /// Recruited from prisoners taken from another side (see
    /// [`crate::prisoners`]): never reinforced or evolved.
    turncoat: bool = false,
}

impl Regiments {
    pub fn capacity(&self) -> usize {
        self.alive.len()
    }

    pub fn len(&self) -> usize {
        self.capacity() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Create a full-strength regiment. `stats` must already be sanitised
    /// (see [`UnitStats::sanitized`]). `None` when the pool is full or the
    /// owner is past [`MAX_PARTIES`](crate::MAX_PARTIES).
    pub(crate) fn spawn(
        &mut self,
        owner: PlayerId,
        unit: UnitId,
        position: FxVec2,
        facing: Angle,
        stats: &UnitStats,
    ) -> Option<RegimentHandle> {
        if usize::from(owner) >= crate::MAX_PARTIES {
            return None;
        }
        let index = self.free.pop()?;
        let i = index as usize;
        self.reset_slot(i);
        self.alive[i] = true;
        self.owner[i] = owner;
        self.unit[i] = unit;
        self.position[i] = position;
        self.facing[i] = facing;
        self.files[i] = stats.files;
        self.frontage[i] = stats.files;
        self.models[i] = stats.models;
        self.hp[i * MAX_MODELS as usize..][..stats.models as usize].fill(stats.hp_per_model);
        self.speed[i] = Fx::from_raw(stats.speed.raw() / TICKS_PER_SECOND as i32);
        self.turn[i] = (stats.turn_rate / TICKS_PER_SECOND).clamp(1, u32::from(u16::MAX)) as u16;
        self.pace[i] = self.speed[i];
        self.full_models[i] = stats.models;
        self.morale[i] = morale::fresh(stats);
        self.break_at[i] = morale::breaking_point(stats, index, self.generation[i]);
        Some(RegimentHandle {
            index,
            generation: self.generation[i],
        })
    }

    /// Give every living regiment of type `unit` its new speed and turn rate
    /// (the rest of its stats are read from the unit table as needed).
    pub(crate) fn retune(&mut self, unit: UnitId, stats: &UnitStats) {
        for i in 0..self.alive.len() {
            if self.alive[i] && self.unit[i] == unit {
                self.retune_slot(i, stats);
            }
        }
    }

    /// Give slot `i` the speed, turn rate and kit of `stats` (see
    /// [`Regiments::retune`]).
    pub(crate) fn retune_slot(&mut self, i: usize, stats: &UnitStats) {
        {
            let old_speed = self.speed[i];
            self.speed[i] = Fx::from_raw(stats.speed.raw() / TICKS_PER_SECOND as i32);
            self.turn[i] =
                (stats.turn_rate / TICKS_PER_SECOND).clamp(1, u32::from(u16::MAX)) as u16;
            // A regiment marching at full speed keeps doing so; a slower
            // ordered pace is kept, but never above the new top speed.
            self.pace[i] = if self.pace[i] == old_speed {
                self.speed[i]
            } else {
                self.pace[i].min(self.speed[i])
            };
            // Shields taken away: the wall comes apart.
            if !stats.can_form(self.formation[i]) {
                self.break_formation(i, stats.files);
            }
            // Long weapons taken away: nothing left to brace.
            if !stats.reach {
                self.braced[i] = false;
            }
            // Bows taken away: nothing left to skirmish with.
            if !stats.can_skirmish() {
                self.skirmish[i] = false;
                self.backing[i] = 0;
            }
        }
    }

    /// Slot `i`, just out of a column or a wedge, forms up as wide as it
    /// kept (see `width_kept`), or else `files`.
    fn leave_own(&mut self, i: usize, files: u16) {
        let files = self.kept_or(i, files);
        self.width_kept[i] = 0;
        self.set_frontage(i, files);
    }

    /// The width slot `i` kept (see `width_kept`), or else `files`.
    pub(crate) fn kept_or(&self, i: usize, files: u16) -> u16 {
        match self.width_kept[i] {
            0 => files,
            kept => kept,
        }
    }

    pub(crate) fn despawn(&mut self, h: RegimentHandle) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        self.alive[i] = false;
        self.plans.release(&mut self.plan[i]);
        self.generation[i] = self.generation[i].wrapping_add(1);
        self.free.push(h.index);
        true
    }

    /// The handle of the regiment that slot `i` was last given up by.
    pub(crate) fn last_handle(&self, i: usize) -> RegimentHandle {
        RegimentHandle {
            index: i as u32,
            generation: self.generation[i].wrapping_sub(1),
        }
    }

    /// Make free slot `h.index` the next one [`Regiments::spawn`] fills, with
    /// `h`'s generation, so a regiment copied from another world keeps its
    /// handle. False if that slot is taken or out of range.
    pub(crate) fn claim(&mut self, h: RegimentHandle) -> bool {
        let i = h.index as usize;
        if i >= self.alive.len() || self.alive[i] {
            return false;
        }
        let Some(k) = self.free.iter().rposition(|&f| f == h.index) else {
            return false;
        };
        let index = self.free.remove(k);
        self.free.push(index);
        self.generation[i] = h.generation;
        true
    }

    /// The handle of the regiment in slot `i`.
    pub(crate) fn handle(&self, i: usize) -> RegimentHandle {
        RegimentHandle {
            index: i as u32,
            generation: self.generation[i],
        }
    }

    pub(crate) fn resolve(&self, h: RegimentHandle) -> Option<usize> {
        let i = h.index as usize;
        (i < self.alive.len() && self.alive[i] && self.generation[i] == h.generation).then_some(i)
    }

    /// Regiment `h`'s slot, if it is alive and `player`'s.
    pub(crate) fn owned(&self, h: RegimentHandle, player: PlayerId) -> Option<usize> {
        self.resolve(h).filter(|&i| self.owner[i] == player)
    }

    /// Regiment `h`'s slot, if it is alive, `player`'s and not routing: one
    /// that takes their orders.
    pub(crate) fn standing(&self, h: RegimentHandle, player: PlayerId) -> Option<usize> {
        self.owned(h, player)
            .filter(|&i| !self.morale_state[i].broken())
    }

    /// Whether slots `i` and `j` stand where melee can reach between them:
    /// both on the ground, or both up on walls (see [`crate::manning`]).
    pub(crate) fn meet(&self, i: usize, j: usize) -> bool {
        self.on_wall[i] == self.on_wall[j]
    }

    /// Whether regiments `i` and `j` fight (see [`Stances::fights`]).
    pub(crate) fn fights(&self, stances: &Stances, i: usize, j: usize) -> bool {
        stances.fights(self.owner[i], self.band[i], self.owner[j], self.band[j])
    }

    /// Whether a regiment of `owner`'s (in no band) and regiment `j` fight.
    pub(crate) fn fights_party(&self, stances: &Stances, owner: PlayerId, j: usize) -> bool {
        stances.fights(owner, 0, self.owner[j], self.band[j])
    }

    /// The live regiment `i` is locked in melee with, if any.
    pub(crate) fn foe(&self, i: usize) -> Option<usize> {
        self.engaged[i].and_then(|h| self.resolve(h))
    }

    pub fn owner(&self, h: RegimentHandle) -> Option<PlayerId> {
        self.resolve(h).map(|i| self.owner[i])
    }

    pub fn position(&self, h: RegimentHandle) -> Option<FxVec2> {
        self.resolve(h).map(|i| self.position[i])
    }

    pub fn get(&self, h: RegimentHandle) -> Option<RegimentView> {
        self.resolve(h).map(|i| self.view(i))
    }

    /// Hit points of each standing soldier, by formation slot.
    pub fn model_hp(&self, h: RegimentHandle) -> Option<&[u16]> {
        self.resolve(h)
            .map(|i| &self.hp[i * MAX_MODELS as usize..][..self.models[i] as usize])
    }

    /// Throw regiment `i` into full disorder, as pushing through friends
    /// does (other combat rules may too); it re-forms over
    /// [`DISORDER_TICKS`](crate::combat::DISORDER_TICKS) once nothing keeps
    /// it there.
    pub(crate) fn disorder(&mut self, i: usize) {
        self.disorder[i] = crate::combat::DISORDER_TICKS;
    }

    /// Throw slot `i` into disorder for `percent` of the usual time (a
    /// charge stopped on braced points, by how hard it came), at least the
    /// usual time and at most twice it.
    pub(crate) fn disorder_for(&mut self, i: usize, percent: u64) {
        let full = u64::from(crate::combat::DISORDER_TICKS);
        self.disorder[i] = (full * percent / 100).clamp(full, 2 * full) as u8;
    }

    /// Slot `i`'s queued orders and attack-move.
    pub(crate) fn plan(&self, i: usize) -> Plan {
        self.plans.get(self.plan[i])
    }

    /// Slot `i`'s queued orders and attack-move from now; false (and
    /// nothing changed) when there is no room left to keep them.
    pub(crate) fn set_plan(&mut self, i: usize, plan: Plan) -> bool {
        self.plans.set(&mut self.plan[i], self.owner[i], plan)
    }

    /// Whether slot `i` is narrower than the frontage it was given: in a
    /// column for tight ground, or still widening out of one (see
    /// [`Regiments::squeeze`]).
    pub(crate) fn narrowed(&self, i: usize) -> bool {
        self.files[i] < self.frontage[i].min(self.models[i])
    }

    /// Whether slot `i` is re-forming file by file just now: one narrowed
    /// that is not stands where its frontage doesn't fit, and stays so.
    pub(crate) fn re_forming(&self, i: usize) -> bool {
        self.narrowed(i) && self.reform[i] > 0
    }

    /// The room between regiment `i`'s files and its ranks as they stand
    /// now: closed up on a bridge or in a gate.
    pub(crate) fn spacing_now(&self, units: &[UnitStats], i: usize) -> (Fx, Fx) {
        let (files, ranks) = units[usize::from(self.unit[i])].spacing(self.formation[i]);
        let ranks = crate::passages::close_up(ranks, self.closed[i]);
        (files, ranks)
    }

    /// Cells a route should keep between slot `i`'s centre and blocked
    /// ground: half the larger side of its block at its full frontage,
    /// and half a tile more, between [`nav::CLEARANCE`] and
    /// [`nav::MAX_BERTH`].
    pub(crate) fn berth(&self, units: &[UnitStats], i: usize) -> u8 {
        let stats = &units[self.unit[i] as usize];
        let files = self.frontage[i].max(self.files[i]);
        Self::berth_of(stats, self.formation[i], files, self.models[i])
    }

    /// The berth of a block of `models` soldiers of `stats` in `files`
    /// files in `formation` (see [`Regiments::berth`]).
    pub(crate) fn berth_of(stats: &UnitStats, formation: Formation, files: u16, models: u16) -> u8 {
        let (w, d) = stats.block_size_in(formation, files, models);
        // Half the side in cells is the side in tiles (2 cells a tile),
        // rounded up, plus one cell.
        let cells = w.max(d).ceil_int() + 1;
        cells.clamp(i32::from(nav::CLEARANCE), i32::from(nav::MAX_BERTH)) as u8
    }

    /// What slot `i` walks the map as: its owner and its load (see
    /// [`nav::Load`]), as every question asked of [`crate::Nav`] takes it.
    #[inline]
    pub(crate) fn tread(&self, i: usize) -> PlayerId {
        nav::tread(self.owner[i], self.load(i))
    }

    /// Whether any unit type in the match weighs `load`.
    pub(crate) fn weighs(&self, load: nav::Load) -> bool {
        self.loads.contains(&load)
    }

    /// Slot `i`'s load on the ground.
    pub(crate) fn load(&self, i: usize) -> nav::Load {
        (self.loads.get(usize::from(self.unit[i]))).map_or(nav::Load::Foot, |&l| l)
    }

    /// Whether slot `i` is standing, not marching (it may be fighting).
    /// What the formation discipline bonus and its readouts go by.
    pub(crate) fn still(&self, i: usize) -> bool {
        self.target[i].is_none() || self.held_fast(i)
    }

    /// Whether slot `i` can't move from where it stands: held by a trap
    /// (see [`crate::traps`]) or in a cocoon (see [`crate::evolve`]).
    pub(crate) fn held_fast(&self, i: usize) -> bool {
        self.trapped_left[i] > 0 || self.cocoon_left[i] > 0
    }

    /// Whether slot `i` is in a cocoon (see [`crate::evolve`]): it can't
    /// move, strike, shoot or rout.
    pub(crate) fn cocooned(&self, i: usize) -> bool {
        self.cocoon_left[i] > 0
    }

    /// Whether slot `i` can't rout: steadfast, a summoned regiment (see
    /// [`crate::powers`]) or in a cocoon.
    pub(crate) fn cant_rout(&self, i: usize) -> bool {
        self.steadfast_left[i] > 0 || self.summoned_left[i] > 0 || self.cocoon_left[i] > 0
    }

    /// Whether slot `j` has a move order and isn't fighting.
    /// Whether regiment `j` marched on its last step (see [`KEEP_STEPPED`]).
    pub(crate) fn stepped(&self, j: usize) -> bool {
        self.keep[j] & KEEP_STEPPED != 0
    }

    /// Whether regiment `j` overlaps a friend past
    /// [`crate::combat::PUSHING`] (see [`KEEP_CROWDED`]).
    pub(crate) fn crowded(&self, j: usize) -> bool {
        self.keep[j] & KEEP_CROWDED != 0
    }

    /// Whether slot `i` keeps no room from slot `j` because they march in
    /// one brigade and either both are in step, each at its place, or `j`
    /// is behind `i` on their way: the one behind keeps its distance, and
    /// the one ahead does not step aside for it (stepping away from a
    /// friend at its heels, it would never get across to its own lane).
    pub(crate) fn leaves_be(&self, i: usize, j: usize) -> bool {
        use crate::brigades::{IN_STEP, STEP_BEHIND};
        let (a, b) = (self.step_with[i], self.step_with[j]);
        a != 0
            && a & !IN_STEP == b & !IN_STEP
            && (a & b & IN_STEP != 0 || self.step_arc[j] + STEP_BEHIND < self.step_arc[i])
    }

    /// Whether regiment `j` marches to a spot it was sent to stand at
    /// (see [`KEEP_PLACE`]).
    pub(crate) fn seeks_place(&self, j: usize) -> bool {
        self.keep[j] & KEEP_PLACE != 0
    }

    pub(crate) fn set_seeks_place(&mut self, j: usize, seeks: bool) {
        self.set_keep(j, KEEP_PLACE, seeks);
    }

    pub(crate) fn set_crowded(&mut self, j: usize, crowded: bool) {
        self.set_keep(j, KEEP_CROWDED, crowded);
    }

    fn set_keep(&mut self, j: usize, flag: u8, on: bool) {
        self.keep[j] = if on {
            self.keep[j] | flag
        } else {
            self.keep[j] & !flag
        };
    }

    fn apart(&self, j: usize) -> u8 {
        self.keep[j] & KEEP_APART
    }

    fn set_apart(&mut self, j: usize, ticks: u8) {
        debug_assert!(ticks <= KEEP_APART);
        self.keep[j] = (self.keep[j] & !KEEP_APART) | ticks.min(KEEP_APART);
    }

    /// Whether slot `i` is a block of soldiers, which drills (small moves
    /// without turning, facing about), not a lone body (a hero, a worker,
    /// a beast).
    pub(crate) fn is_block(&self, i: usize) -> bool {
        self.models[i] > 1
    }

    /// Where slot `j` stands: where it stood before it stepped aside to
    /// make way (see `Combat::make_way`), else where it is.
    pub(crate) fn stands(&self, j: usize) -> FxVec2 {
        self.home[j].unwrap_or(self.position[j])
    }

    pub(crate) fn marching(&self, j: usize) -> bool {
        self.target[j].is_some() && self.engaged[j].is_none()
    }

    /// Slot `i` is gone from its fight altogether: out of it, and nobody
    /// still locked with it to press after it.
    pub(crate) fn vanish_from_fight(&mut self, i: usize) {
        let h = self.handle(i);
        for k in 0..self.alive.len() {
            if self.engaged[k] == Some(h) {
                self.leave_fight(k);
            }
        }
        self.leave_fight(i);
    }

    /// Regiment `i` stops going round its foe (see `combat::Round`), if it
    /// was: the ticks it spent on the way are not crowded turns of its next
    /// fight.
    pub(crate) fn end_round(&mut self, i: usize) {
        self.round[i] = None;
        self.crowded[i] = 0;
    }

    /// Slot `i` makes for `foe` as an attack does, no longer marching to a
    /// spot it was sent to stand at (see [`KEEP_PLACE`]): only that part
    /// of [`Regiments::attack`], which also ends going round and lifts
    /// bracing, holding, backing and the rest, for a fight taken on in
    /// the middle of one.
    pub(crate) fn take_on(&mut self, i: usize, foe: RegimentHandle) {
        self.attack_target[i] = Some(foe);
        self.set_seeks_place(i, false);
    }

    /// Light (or put out) a regiment's torches; returns whether that
    /// changed anything.
    pub(crate) fn light(&mut self, h: RegimentHandle, lit: bool) -> bool {
        let Some(i) = self.resolve(h) else {
            return false;
        };
        core::mem::replace(&mut self.torches[i], lit) != lit
    }

    /// Live regiments in index order, for presentation and tests.
    pub fn iter(&self) -> impl Iterator<Item = RegimentView> + '_ {
        (0..self.alive.len())
            .filter(|&i| self.alive[i])
            .map(|i| self.view(i))
    }

    /// `player`'s live regiments, in slot order, without reading each
    /// one's whole [`RegimentView`] as [`Regiments::iter`] does.
    pub fn owned_by(&self, player: PlayerId) -> impl Iterator<Item = RegimentHandle> + '_ {
        (0..self.alive.len())
            .filter(move |&i| self.alive[i] && self.owner[i] == player)
            .map(|i| self.handle(i))
    }

    pub(crate) fn hash_into(&self, h: &mut StateHasher) {
        // No party past MAX_PARTIES ever gets a bonus.
        for bonus in &self.party_morale[..crate::MAX_PARTIES] {
            bonus.hash(h);
        }
        h.u32(self.len() as u32);
        for i in 0..self.alive.len() {
            h.u8(u8::from(self.alive[i]));
            h.u16(self.generation[i]);
            if self.alive[i] {
                self.hash_fields(i, h);
            }
        }
    }
}

/// A step of `stepped` tiles in one tick, as hundredths of a tile a second.
pub(crate) fn hundredths_per_second(stepped: Fx) -> u32 {
    let raw = u64::try_from(stepped.raw()).unwrap_or(0);
    // Rounded to the nearest, as a speed in whole tiles a tick isn't
    // quite whole in fixed point.
    ((raw * u64::from(crate::TICKS_PER_SECOND) * 100 + (1 << 15)) >> 16).min(u64::from(u16::MAX))
        as u32
}

pub(crate) fn hash_handle(h: &mut StateHasher, handle: Option<RegimentHandle>) {
    match handle {
        Some(r) => {
            h.u8(1);
            h.u32(r.index);
            h.u16(r.generation);
        }
        None => h.u8(0),
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;
    use crate::scenario::{DRILL_UNITS, Drill, ribs_map};
    use crate::state::codec::{Codec, written};
    use crate::{Capacities, Ground, MatchSetup, World};

    /// A world mid-battle, blocks pushing in melee.
    fn mid_melee() -> (World, Drill) {
        let nav = ribs_map(256);
        let mut world = World::new(&MatchSetup {
            seed: 31,
            capacities: Capacities::default(),
            units: &DRILL_UNITS,
            map_tiles: 256,
            nav: &nav,
            teams: &[],
            ground: Ground::FLAT,
            champions: false,
            sky: crate::Sky::STILL,
            generals: true,
        });
        let mut drill = Drill::new(7);
        drill.regiments_per_player = 20;
        drill.unit_of = |p, _, _| [0, 1, 3, 0][p as usize % 4];
        let mut commands = Vec::new();
        while !world.regiments.pressing.iter().any(|&p| p != 0) {
            assert!(world.tick_count() < 900, "no block ever pushed");
            drill.commands_for(&world, &mut commands);
            world.tick(&commands);
        }
        (world, drill)
    }

    #[test]
    fn a_stride_is_written_as_its_old_two_counts() {
        let mut reachable = vec![(Stride::Fresh, [0, 0])];
        reachable.extend((1..=RUN_TICKS).map(|n| (Stride::Running(n), [n, 0])));
        reachable.extend((1..=WINDED_TICKS).map(|n| (Stride::Winded(n), [0, n])));
        for (stride, old) in reachable {
            assert_eq!(written(stride), old, "{stride:?}");
        }
        // Every pair of counts with no more than one running down reads
        // back as itself. The old fields never held both.
        for run in 0..=u8::MAX {
            for winded in 0..=u8::MAX {
                let read = Stride::read(&mut &[run, winded][..]);
                if run > 0 && winded > 0 {
                    assert_eq!(read, None, "{run} {winded}");
                } else {
                    assert_eq!(read.map(written), Some(vec![run, winded]));
                }
            }
        }
    }

    /// A check that [`Stride`] counts as the old fields did.
    #[test]
    fn a_stride_wears_and_ends_as_the_old_counts_did() {
        // The old `wear_orders` and `end_run`, on `run_left` and
        // `winded_left`: winded counts down first, so a run that ends
        // here is winded for all of WINDED_TICKS from the next tick.
        fn wear(mut run: u8, mut winded: u8, stop: bool) -> [u8; 2] {
            winded = winded.saturating_sub(1);
            if run > 0 {
                if run == 1 || stop {
                    run = 0;
                    winded = WINDED_TICKS;
                } else {
                    run -= 1;
                }
            }
            [run, winded]
        }
        fn end(run: u8, winded: u8) -> [u8; 2] {
            if run > 0 {
                [0, WINDED_TICKS]
            } else {
                [run, winded]
            }
        }
        let fresh = [(0, 0)];
        let pairs = (fresh.into_iter())
            .chain((1..=u8::MAX).map(|n| (n, 0)))
            .chain((1..=u8::MAX).map(|n| (0, n)));
        for (run, winded) in pairs {
            let stride = Stride::read(&mut &[run, winded][..]).unwrap();
            for stop in [false, true] {
                let mut worn = stride;
                worn.wear(|| stop);
                assert_eq!(written(worn), wear(run, winded, stop), "{stride:?} {stop}");
            }
            let mut ended = stride;
            ended.end();
            assert_eq!(written(ended), end(run, winded), "{stride:?}");
        }
        let mut fresh = Stride::Fresh;
        fresh.start();
        assert_eq!(written(fresh), [RUN_TICKS, 0]);
    }

    #[test]
    fn stuck_is_written_as_its_old_byte() {
        let reachable = (core::iter::once((Stuck::Free, 0)))
            .chain((1..UNSTICK_TICKS).map(|n| (Stuck::Kept(n), n)))
            .chain((0..=UNSTICK_TICKS).map(|t| (Stuck::Through(t), GHOST + t)));
        for (stuck, old) in reachable {
            assert_eq!(written(stuck), [old], "{stuck:?}");
        }
        // And every byte reads back as itself.
        for b in 0..=u8::MAX {
            assert_eq!(Stuck::read(&mut &[b][..]).map(written), Some(vec![b]));
        }
    }

    /// A check that [`Stuck`] counts as the old field did.
    #[test]
    fn stuck_counts_as_the_old_byte_did() {
        for b in 0..=u8::MAX {
            let stuck = Stuck::read(&mut &[b][..]).unwrap();
            // The old byte marched through from GHOST up, GHOST itself
            // too: a 41-tick march through after 40 kept back.
            assert_eq!(stuck.through(), b >= GHOST, "{b}");
            let mut next = stuck;
            let old = if stuck.through() {
                next.step_through();
                if b - 1 < GHOST { 0 } else { b - 1 }
            } else {
                next.kept_back();
                if b + 1 >= UNSTICK_TICKS {
                    GHOST + UNSTICK_TICKS
                } else {
                    b + 1
                }
            };
            assert_eq!(written(next), [old], "{b}");
        }
    }

    fn hash(r: &Regiments) -> u64 {
        let mut h = StateHasher::new();
        r.hash_into(&mut h);
        h.finish()
    }

    #[test]
    fn every_field_reaches_the_state_hash() {
        let (world, _) = mid_melee();
        let regs = &world.regiments;
        let i = (0..regs.capacity()).find(|&i| regs.alive[i]).unwrap();
        let before = hash(regs);
        for (k, name) in Regiments::FIELDS.iter().enumerate() {
            let mut changed = regs.clone();
            changed.change(i, k);
            assert_ne!(hash(&changed), before, "{name} isn't hashed");
        }
        // And the fields outside the list.
        let mut changed = regs.clone();
        changed.hp[i * MAX_MODELS as usize] ^= 1;
        assert_ne!(hash(&changed), before, "hp isn't hashed");
        let mut changed = regs.clone();
        changed.generation[i] ^= 1;
        assert_ne!(hash(&changed), before, "generation isn't hashed");
        let mut changed = regs.clone();
        changed.party_morale[crate::MAX_PARTIES - 1] = 5;
        assert_ne!(hash(&changed), before, "party morale isn't hashed");
        // A plan's every part, wherever in the pool it is kept.
        let step = crate::orders::Step::Move {
            target: FxVec2::from_ints(3, 4),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
            hunt: true,
            brigade: 0,
        };
        let mut queued = Plan::NONE;
        queued.queue.push(step);
        let hunting = Plan {
            hunt: Some(step),
            ..Plan::NONE
        };
        let diverted = Plan {
            diverted: true,
            ..hunting
        };
        let mut hashes = alloc::vec![before];
        for plan in [queued, hunting, diverted] {
            let mut changed = regs.clone();
            assert!(changed.set_plan(i, plan));
            hashes.push(hash(&changed));
        }
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(hashes.len(), 4, "a plan isn't hashed in full");
        let mut changed = regs.clone();
        changed.despawn(changed.handle(i));
        assert_ne!(hash(&changed), before, "who is alive isn't hashed");
    }

    /// Falling back is at half pace, whatever the order before it: a block
    /// still on a short drilled move must not back away at drilled pace
    /// (full ahead, three quarters sideways).
    #[test]
    fn falling_back_ends_a_drilled_move() {
        let mut regs = Regiments::with_capacity(4);
        let stats = DRILL_UNITS[0].sanitized();
        let h = (regs.spawn(0, 0, FxVec2::from_ints(50, 50), Angle::ZERO, &stats)).unwrap();
        let i = regs.resolve(h).unwrap();
        let order = Order {
            target: FxVec2::from_ints(52, 50),
            facing: None,
            files: 0,
            pace: Fx::ZERO,
        };
        assert!(regs.order(h, order));
        assert!(regs.drill[i], "a short move is drilled");
        assert!(regs.fall_back(h, FxVec2::from_ints(50, 56)));
        assert!(!regs.drill[i], "falls back at drilled pace");
    }

    /// An attack on another foe calls off going round the last one, and
    /// its ticks on the way with it: they are not crowded turns. Not going
    /// round, a block locked in a fight keeps the crowded turns of that
    /// fight whatever it is ordered onto (the fight resets them when its
    /// foe changes).
    #[test]
    fn a_new_attack_leaves_no_crowded_turns() {
        let mut regs = Regiments::with_capacity(4);
        let stats = DRILL_UNITS[0].sanitized();
        let at = |x| FxVec2::from_ints(x, 50);
        let me = (regs.spawn(0, 0, at(50), Angle::ZERO, &stats)).unwrap();
        let old = (regs.spawn(1, 0, at(60), Angle::ZERO, &stats)).unwrap();
        let new = (regs.spawn(1, 0, at(70), Angle::ZERO, &stats)).unwrap();
        let i = regs.resolve(me).unwrap();
        assert!(regs.attack(me, old));
        regs.round[i] = core::num::NonZeroU8::new(1);
        regs.crowded[i] = 30;
        // The same order again keeps it on its way round.
        assert!(regs.attack(me, old));
        assert_eq!(regs.round[i], core::num::NonZeroU8::new(1));
        assert_eq!(regs.crowded[i], 30);
        assert!(regs.attack(me, new));
        assert_eq!(regs.round[i], None);
        assert_eq!(regs.crowded[i], 0);
        // Locked with `old` and crowded, not going round: ordered onto
        // `new`, its turns crowded against `old` stand.
        assert!(regs.attack(me, old));
        regs.crowded[i] = 12;
        assert!(regs.attack(me, new));
        assert_eq!(regs.crowded[i], 12);
    }
}
