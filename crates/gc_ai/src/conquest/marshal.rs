//! The Marshal: a Conquest mind's army (docs/18-ai.md, "Marshal"). New
//! regiments gather at a rally point in front of home; once the army is
//! big enough it marches on the nearest enemy building it knows of, or
//! goes to look at an enemy start, and knocks down what it finds. It turns
//! back to defend when its own buildings are attacked, and falls back to
//! rebuild when an attack has cost it most of its army. Fighting itself is
//! the Captain's ([`crate::captain`]): whenever enemies come near, a
//! Captain takes the army through the battle on a look that holds only
//! that army and the enemies about it, so the battle layers play exactly
//! as they do in a Field Battle.

use gc_sim::economy::SUPPLY_LIMIT;
use gc_sim::nav::Load;
use gc_sim::siege_kit::Engine;
use gc_sim::structures::{Role, StructureHandle};
use gc_sim::{HeartPace, MoraleState, PlayerId, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;
use std::cell::OnceCell;

mod answer;

use super::beat::Beat;
use super::calls::{Calls, Say};
use super::creeper::Creeper;
use super::loads::Verdict;
use super::menders;
use super::moats::{self, Moats, Way};
use super::pilgrim::Pilgrim;
use super::raider::Raider;
use super::saboteurs::Saboteurs;
use super::scout::Scout;
use super::sovereign::{self, PushPhase};
use super::spymaster::{Sighted, WORKS_REACH, enemy_buildings, fights, friendly, unit_of};
use super::steward::siegework;
use super::storm::{self, Storm};
use super::walls;
use super::wallwatch::Wallwatch;
use super::withdraw::{self, Withdrawal};
use super::{Sense, march_load, spymaster};
use crate::captain::{Captain, Ctx};
use crate::difficulty::Knobs;
use crate::hazards::Hazards;
use crate::orders::{Act, Orders, ROUTINE, Want, brigade_group, siege_group};
use crate::perception::{Class, Perception, Seen, right_of, to_fx_vec, v2};
use crate::personality::Personality;
use crate::river::Crest;

/// Ticks between the Marshal's looks.
const THINK_TICKS: u32 = TICKS_PER_SECOND;
/// Enemies within this many tiles of the army start a battle.
const ENGAGE: f32 = 36.0;
/// A battle takes in everyone within this many tiles of the army's middle.
const BATTLE_REACH: f32 = 60.0;
/// A battle ends after this many ticks with no enemy standing near.
const QUIET_TICKS: u32 = 8 * TICKS_PER_SECOND;
/// How far from a flooding rally point it looks for dry ground, tiles.
const RALLY_DRY_REACH: i32 = 24;
/// Ticks between looks for enemies near the army.
const LOOK_TICKS: u32 = 4;
/// How long it gathers after falling back before setting out again.
const REGROUP_TICKS: u32 = 30 * TICKS_PER_SECOND;
/// Ticks it contests the Titan's Heart, never holding it,
/// before it gives the Heart a rest and raids a base instead.
const HEART_PATIENCE: u32 = 10 * 60 * TICKS_PER_SECOND;
/// Times it is beaten back from the Heart before it raids a base instead:
/// against one enemy, and against two or more, whose armies pile onto the
/// Heart in turn and none holds it long.
const HEART_BEATEN: u8 = 2;
const HEART_BEATEN_MANY: u8 = 1;
/// Ticks such a raid lasts, Heart or no Heart.
const RAID_TICKS: u32 = 8 * 60 * TICKS_PER_SECOND;
/// Odds (from the estimator, -1 to +1) a level that weighs them wants
/// before it attacks, and how much more a fully cautious one wants.
const ODDS_NEEDED: f32 = 0.05;
const ODDS_CAUTION: f32 = 0.3;
/// The share of its supply cap a besieger storms held ground with, and the
/// most minutes it gathers for that.
const STORM_SHARE: f32 = 0.6;
const STORM_PATIENCE: f32 = 3.0;
/// How far from the ground it holds a Siege's defender fights, tiles: short
/// of the attackers' own base, which it would otherwise shut them up in.
const LEASH: f32 = 28.0;
/// What each minute an attack is overdue takes off the odds it needs.
const ODDS_PER_MINUTE: f32 = 0.15;
/// No creeping party sets out this long before an attack is due, nor for
/// this long after, while the army gathers for it.
const CREEP_BEFORE: u32 = 60 * TICKS_PER_SECOND;
const CREEP_AFTER: u32 = 120 * TICKS_PER_SECOND;
/// What each minute an attack is overdue takes off the wave it waits for,
/// and the least share of it that does. Its first comes when its level
/// says it does, so it waits less (but for an opening's own small one).
const WAVE_PER_MINUTE: f32 = 0.08;
const FIRST_PER_MINUTE: f32 = 0.25;
const LEAST_WAVE: f32 = 0.6;
/// Tiles of distance that cost as much as 1 of odds, when choosing whom to
/// attack.
const ODDS_PER_DISTANCE: f32 = 400.0;
/// The odds below which a timing push stays home.
const PUSH_ODDS: f32 = -0.15;
/// What going for the enemy its Sovereign chose is worth, in odds.
const FOCUS_BONUS: f32 = 0.3;
/// Enemies of two or more sides with fighters within this many tiles of
/// the Heart, and none holding it, are a brawl there: an army setting out
/// leaves them to it and goes for a base.
const BRAWL_REACH: f32 = 20.0;
/// An attacking army this many times the enemies' supply about a battle
/// sends only some to it: those nearest, about [`SENT_SHARE`] times their
/// supply and at least [`SENT_FEWEST`] regiments.
const OVERWHELM: f32 = 4.0;
const SENT_SHARE: f32 = 2.0;
const SENT_FEWEST: usize = 3;
/// An attack under way on a base turns back for the Heart only once an
/// enemy has held it this long: in a game of four, someone holds it for a
/// moment every few minutes, and armies that turned back each time never
/// broke a base.
const HEART_ALARM: u32 = 60 * TICKS_PER_SECOND;
/// Supply short of its ceiling that counts as capped.
const CAP_SLACK: u32 = 8;
/// Seconds without a threat at home before an attack sets out again:
/// enemies going to and fro at the edge of its ground turned a whole army
/// round every few seconds.
const CALM: u32 = 12;
/// Enemies within this many tiles of its buildings are a threat to home.
const THREAT: f32 = 30.0;
/// Enemies at an outlying building call the whole army home once they are
/// this share of its soldiers.
const THREAT_SHARE: f32 = 0.25;
/// Enemies at home call it back once they are this share: a lone raider
/// or scout by the hall called a winning army back from every attack, and
/// games of four went undecided.
const HOME_SHARE: f32 = 0.1;
/// Regiments holding the Heart stand this far from its middle; the rest
/// screen them further out.
const HEART_RING: f32 = 3.5;
const HEART_SCREEN: f32 = 11.0;
/// Regiments in the Heart's inner ring.
const HEART_HOLDERS: usize = 6;
/// A raid worth up to this share of its army's supply, with the army this
/// far off (tiles) on an attack, is left to a guard worth this many times
/// the raiders.
const GUARD_MOST: f32 = 0.25;
const GUARD_FROM: f32 = 50.0;
const GUARD_ODDS: f32 = 1.6;
/// Raiders worth this share of the army or more need every regiment, the
/// Pilgrim's too.
const ALL_HANDS: f32 = 0.5;
/// The priority of a besieger's marches to its ground and its stand-off,
/// and of the places round the ground: above [`ROUTINE`], which waits on
/// orders a long fight keeps spending.
const PRESSING: u8 = 2;
/// The groups of those sent back to refill, one for each reinforcement
/// point: spots this near each other, in tiles, are by the same one.
const REFILLING: u32 = 0x1000_0000;
const SAME_POINT: f32 = 24.0;
/// Regiments farther than this from the ground they hold march up to it
/// as one body before each takes its place, in tiles.
const RING_NEAR: f32 = ENGAGE;
/// The rally point stands this far from home towards the enemy.
const RALLY_OUT: f32 = 16.0;
/// Within this many tiles of its target the army goes for the buildings.
const AT_TARGET: f32 = 20.0;
/// An army on the march that comes no nearer its target than this in
/// [`STUCK_TICKS`] (out of battle) can't get at it: close, it knocks down
/// what is in the way; further off, or still no nearer after as long
/// again, it leaves that building be for [`GIVE_UP_TICKS`]. Armies at
/// a building across water from them marched to and fro for the rest of
/// the match.
const NEARER: f32 = 4.0;
const STUCK_TICKS: u32 = 60 * TICKS_PER_SECOND;
const GIVE_UP_TICKS: u32 = 5 * 60 * TICKS_PER_SECOND;
/// Buildings this near one it gave up on are left be with it.
const GIVEN_UP_REACH: f32 = 12.0;
/// How far from a foot regiment an enemy holding a raised wall is climbed
/// to on ladders, in tiles.
const CLIMB_REACH: f32 = 14.0;
/// The share of those knocking a base down that may climb its walls.
const CLIMBERS_SHARE: usize = 2;
/// The most sent up by a gate to open it from inside, and how long they may
/// take over it, seconds.
const CLIMBERS_MOST: usize = 3;
const CLIMB_GRACE: u32 = 45;
/// A Siege's defender weighs a retake against every attacker this near the
/// ground, in tiles: those standing on it and those that would come back
/// for it.
const RETAKE_REACH: f32 = 100.0;
/// How far from a docked siege tower foot are sent over it, in tiles.
const FOLLOW_REACH: f32 = 30.0;
/// How far a siege engine marching on a fortification may get ahead of the
/// nearest of its army's other regiments, in tiles: it keeps behind their
/// front (an engine hurts no regiment, so alone it is easy prey).
const ESCORT_LEAD: f32 = 6.0;
/// Within this many tiles of its fortification (or its range, if longer)
/// an engine goes on to it whether its army is near or not.
const ESCORT_FREE: f32 = 20.0;
/// How near a siege engine goes to a fortification it has not seen yet,
/// tiles: inside any unit's sight.
const SIGHTING: f32 = 8.0;
/// How near the wall tile it was sent to a siege tower stands once it is
/// at it, and how far from one it could not dock at it tries the next,
/// tiles.
const AT_DOCK: f32 = 6.0;
const DOCK_APART: f32 = 3.0;
/// How long it leaves such a tile be.
const DOCK_AGAIN: u32 = 120 * TICKS_PER_SECOND;
/// Enemies this near home are met from its raised walls, in tiles: up to
/// [`WALL_MEN`] of its archers (or foot) man the stretch nearest them,
/// within [`MAN_REACH`] of them.
const MAN_HOME: f32 = 30.0;
const MAN_REACH: f32 = 16.0;
const WALL_MEN: usize = 2;
/// How near its walls attackers must come for a Siege's defender to man
/// them, in tiles: far enough that its men are up before the ladders are.
const MAN_EARLY: f32 = 30.0;
/// The most a General keeps on walls wide enough for two ranks; how many
/// tiles nearer the enemy a stretch by a gate counts as; and how far apart
/// two stretches are best manned, tiles.
const RANKS_MOST: usize = 4;
const RANKS_EVERY: u32 = 3;
const GATE_WORTH: f32 = 6.0;
const STRETCH: f32 = 12.0;
/// A regiment sent onto a wall (its own to man, or an enemy's to climb)
/// that is not up it after this many seconds is given up on: it is kept
/// off walls till the fight ends and does something else.
const WALL_GRACE: u32 = 20;
/// A start counts as looked at once a regiment comes this near it.
const SCOUTED: f32 = 14.0;
/// Regiments within this many tiles of the rally point are waiting there.
const WAITING: f32 = 20.0;
/// A besieger sets out once this share of its army's fighters, and of each
/// ally's, stand gathered within [`GATHER_REACH`] tiles of where most of
/// them are (or are at the ground already), or after [`GATHER_MOST`]
/// waiting: armies that went one at a time were beaten one at a time.
const GATHERED: f32 = 0.7;
const GATHER_REACH: f32 = 30.0;
const GATHER_MOST: u32 = 45 * TICKS_PER_SECOND;
/// Fighters this near the ground, in tiles, are up at it (standing off
/// from it, or in it).
const AT_GROUND: f32 = STAND_NEAREST + 20.0;
/// A Siege's defender sallies with up to [`SALLY_RIDERS`] of its fast
/// regiments against an enemy siege engine or worker within [`SALLY_REACH`]
/// tiles of its line with no enemy fighter within [`SALLY_GUARD`] of it,
/// for [`SALLY_MOST`] at most: an engine hurts no regiment, so alone it is
/// easy prey.
const SALLY_RIDERS: usize = 2;
const SALLY_REACH: f32 = 60.0;
const SALLY_GUARD: f32 = 16.0;
const SALLY_MOST: u32 = 40 * TICKS_PER_SECOND;
/// An ally's fighters this near walled ground a besieger means to storm
/// count in the fight's odds, in tiles: standing off from it, or in it.
const ALLY_REACH: f32 = 80.0;
/// Tiles between regiments marching abreast.
const ABREAST: f32 = 7.0;
/// The most regiments in one row of a march: more form further rows
/// behind (a line of twenty abreast is 140 tiles wide and fits no
/// valley).
const ROW_MOST: usize = 6;
/// Tiles between one row of a march and the next.
const ROW_BEHIND: f32 = 6.0;
/// A regiment at home below this share of its soldiers goes to reinforce.
const MEND_BELOW: f32 = 0.85;
/// An army holds a Bloodseep it went for until it has been open this long,
/// so its workers can come.
const SEEP_HOLD: u32 = 90 * TICKS_PER_SECOND;

/// The regiments of `view` that `may` get clear of what the land is about
/// to do to them (see [`Hazards`]), with the floods `crests` coming down
/// on fords.
fn get_clear(
    s: &Sense,
    view: &Perception,
    crests: &[Crest],
    may: impl Fn(&Seen) -> bool,
    wants: &mut Vec<Want>,
) {
    let hazards = Hazards {
        view,
        world: s.world,
        terrain: s.terrain,
        party: s.party,
        river: s.river,
        crests,
        eyes: &s.river_eyes(),
    };
    hazards.get_clear(may, wants);
}

/// The Bloodseep a Tremor's beacon stands over (or a hermit told it of
/// before that), or the last to open, while
/// it has been open less than [`SEEP_HOLD`].
fn seep_to_take(s: &Sense) -> Option<Vec2> {
    if let Some(b) = s.world.coming_seep(s.party, s.now) {
        return Some(v2(b.at));
    }
    (s.world.titan().seeps())
        .filter(|v| v.opened_at.is_some_and(|t| s.now < t + SEEP_HOLD))
        .last()
        .map(|v| v2(v.at))
}

/// A personality that likes ambushes this much (0 to 100) attacks into
/// heavy Gut Fog; the rest wait for it to drift off.
const FOG_AMBUSHER: u8 = 50;
/// One out on an attack goes back to reinforce below this share.
const MEND_OUT_BELOW: f32 = 0.5;
/// What it notes when it gives up a fight before it has cost it the army.
const DRAWING_OFF: &str = "This fight is lost: drawing off";
/// An attack falls back once the army is down to this share of the
/// soldiers it set out with.
const FALL_BACK_SHARE: f32 = 0.35;
/// Reinforcements at the rally point set out to join the attack once there
/// are this many regiments.
const REINFORCE: usize = 3;
/// Supply in fighters it attacks with at the start, what it adds each
/// minute, and the most it waits for.
const FIRST_WAVE: f32 = 16.0;
const PER_MINUTE: f32 = 2.5;
const BIGGEST_WAVE: f32 = 70.0;

/// What the army is for now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    /// Gathering at the rally point.
    Gather,
    /// Going to meet enemies at its buildings.
    Defend(Vec2),
    /// Marching on an enemy building, or to look at a start.
    Attack(Vec2),
    /// Taking and holding the Titan's Heart.
    Heart(Vec2),
    /// Contesting a Bloodseep a Tremor marks or has just opened (see
    /// [`seep_to_take`]).
    Seep(Vec2),
    /// Standing by an ally that called for it, or going where it asked
    /// (see [`super::calls`]).
    Aid(Vec2),
    /// Beaten, and on its way home to the rally point (see
    /// [`super::withdraw`]).
    Withdraw(Vec2),
}

impl Goal {
    pub fn name(&self) -> &'static str {
        match self {
            Goal::Gather => "gathering",
            Goal::Defend(_) => "defending",
            Goal::Attack(_) => "attacking",
            Goal::Heart(_) => "holding the Heart",
            Goal::Seep(_) => "contesting a Bloodseep",
            Goal::Aid(_) => "helping an ally",
            Goal::Withdraw(_) => "falling back",
        }
    }

    /// Whether the army is out on something of its own choosing, to be
    /// weighed as it goes, reinforced, and left when it costs too much.
    fn is_out(self) -> bool {
        matches!(
            self,
            Goal::Attack(_) | Goal::Heart(_) | Goal::Seep(_) | Goal::Aid(_)
        )
    }

    /// Where it is for, if anywhere in particular.
    pub fn place(self) -> Option<Vec2> {
        match self {
            Goal::Gather => None,
            Goal::Defend(at)
            | Goal::Attack(at)
            | Goal::Heart(at)
            | Goal::Seep(at)
            | Goal::Aid(at)
            | Goal::Withdraw(at) => Some(at),
        }
    }
}

/// What the army is about, for whoever helps it on its way (the Steward's
/// faction powers).
#[derive(Clone, Copy)]
pub struct Errand<'a> {
    pub goal: Goal,
    /// Where the enemies of its battle are, while it is in one.
    pub battle: Option<Vec2>,
    /// The regiments out on it.
    pub out: &'a [RegimentHandle],
}

/// A fight under way: a Captain and the look it fights on.
struct Battle {
    captain: Captain,
    view: Perception,
    /// Where the enemies it fights were last seen together.
    at: Vec2,
    quiet_since: Option<u32>,
    next_think: u32,
}

pub struct Marshal {
    think: Beat,
    look: Beat,
    pub goal: Goal,
    /// Where new regiments gather.
    pub rally: Option<Vec2>,
    /// The regiments out on the attack (the rest wait at the rally point).
    out: Vec<RegimentHandle>,
    /// Soldiers it set out with.
    set_out_with: u32,
    /// Starts looked at and found empty, by index.
    scouted: Vec<usize>,
    battle: Option<Battle>,
    /// What its allies ask of it, and what it tells them.
    pub(super) calls: Calls,
    /// How its fight is going, and since when it has been going home.
    withdrawal: Withdrawal,
    /// The regiments seeing off a raid on its buildings while the rest of
    /// the army carries on with its attack, and where the raiders are.
    guard: Vec<RegimentHandle>,
    raid: Option<Vec2>,
    /// The enemies at its buildings take all it has to see them off.
    all_hands: bool,
    /// The regiments standing on the Titan's Heart: the Marshal keeps them
    /// there, out of the Captain's battle, which would draw them off it.
    holders: Vec<RegimentHandle>,
    /// The regiments it has sent onto its own walls against enemies at
    /// home, and the tile each holds: kept there, out of the Captain's
    /// battle, until the enemies are gone.
    manning: Vec<(RegimentHandle, StructureHandle, u32)>,
    /// Regiments sent up walls since the tick in each, to man or to climb.
    climbing: Vec<(RegimentHandle, u32)>,
    /// Regiments that did not get up a wall in time: not sent again till
    /// the fight ends.
    off_walls: Vec<RegimentHandle>,
    /// Its watch over its own walls: who stands behind a hole, throws
    /// enemies off, or falls back.
    wallwatch: Wallwatch,
    /// Regiments at home sent to stand by a reinforcement point until they
    /// are back to full strength (see [`gc_sim::reinforce`]).
    mending: Vec<RegimentHandle>,
    /// After falling back, it gathers until this tick before setting out.
    regroup_until: u32,
    /// When home was last under threat, and [`CALM`] on.
    calm_from: u32,
    /// When it may next attack at its level's pace (see [`super::pace`]):
    /// set at its first look, and as each attack is beaten.
    attack_from: Option<u32>,
    /// Since when it has gone for the Heart without holding it.
    contesting_since: Option<u32>,
    /// Times it has been beaten back from the Heart since it last raided.
    heart_beaten: u8,
    /// Until this tick it raids and leaves the Heart alone.
    raid_until: u32,
    /// It has set out on an attack or for the Heart: its opening's first
    /// wave is spent.
    attacked: bool,
    /// The building it marches on (or the walled ground a besieger
    /// storms), the nearest its army's middle has come to it, and since
    /// when it has come no nearer (see [`no_nearer_since`]).
    approach: Option<(Vec2, f32, u32)>,
    /// In a Siege, whether its army stands off from walled ground while
    /// its siege kit works (see [`Marshal::siege_approach`]).
    standing_off: bool,
    /// The walled ground it first stood off from, and when (see
    /// [`Marshal::siege_approach`]).
    invest_clock: Option<(Vec2, u32)>,
    /// The ramp site whose foot it holds for a ramp, and since when (see
    /// [`Marshal::ramp_foot`]).
    ramp_site: Option<(usize, u32)>,
    /// Since when a besieger ready to set out has waited for its army and
    /// its allies' to gather (see [`together`]).
    gather_since: Option<u32>,
    /// Siege ground it went for while the enemy held it: once its side
    /// holds it, it gathers there (see [`Marshal::decide`]).
    storming: Option<Vec2>,
    /// The walled ground it stormed last with its army come up (see
    /// [`Marshal::siege_approach`]).
    mustered: Option<Vec2>,
    /// Wall tiles its siege towers stood before and could not dock at, and
    /// till when each is left be.
    no_dock: Vec<(StructureHandle, u32)>,
    /// Whether a Siege's attackers are near its walls (see [`besiegers`]).
    besieged: bool,
    /// Whether it keeps men on its walls in a Siege: against attackers near
    /// them, or before any show (see [`outer_walls`]).
    posted: bool,
    /// A Siege defender's riders sent against an enemy siege engine or
    /// worker nobody guards: the rider, its prey, and since when (see
    /// [`Marshal::sally`]).
    sallies: Vec<(RegimentHandle, RegimentHandle, u32)>,
    /// No new sally before this tick: one ended by running out of time
    /// would otherwise go again at once after the same prey.
    sally_rest: u32,
    /// Buildings it could not get at, and until when it leaves them be.
    given_up: Vec<(Vec2, u32)>,
    pub(crate) orders: Orders,
    wants: Vec<Want>,
    battle_wants: Vec<Want>,
    /// The fast regiment it lends to look at the map: not part of the army.
    pub scout: Scout,
    /// The small fast party it lends to raid enemy workers: not part of
    /// the army either.
    pub raider: Raider,
    /// The party it lends to clear creep camps: not part of the army.
    pub creeper: Creeper,
    /// The regiment it lends out to take Shrines.
    pub pilgrim: Pilgrim,
    /// The party it lends out against dams and moats.
    pub saboteurs: Saboteurs,
    /// Holds regiments short of a ford a flood's crest will cut.
    pub fordwatch: super::fordwatch::Fordwatch,
    /// Keeps regiments the way over a river won't bear out of the wave.
    loads: super::loads::Loads,
    /// Gets its attacks over a moat.
    moats: Moats,
    /// The new way over a river it watches (see [`super::crossings`]).
    crossings: super::crossings::Crossings,
    /// What it believes of each enemy's army, as of its last think. Only
    /// for the AI lens to show.
    pub belief: Vec<spymaster::Belief>,
    /// How it last weighed its army against each enemy's (-1 to +1), by
    /// owner, and the tick it did. Only for the AI lens to show.
    pub odds: Vec<(u8, f32, u32)>,
    /// The supply it has gathered, the wave it waits for, and whether it
    /// is ready to set out (its wave gathered, or its supply full), as of
    /// its last think. Only for the AI lens to show.
    pub wave: Option<(u32, u32, bool)>,
}

impl Marshal {
    pub fn new(party: PlayerId, reaction_ticks: u32, orders_per_minute: u32) -> Marshal {
        Marshal {
            think: Beat::default(),
            look: Beat::default(),
            goal: Goal::Gather,
            rally: None,
            out: Vec::new(),
            set_out_with: 0,
            scouted: Vec::new(),
            battle: None,
            calls: Calls::default(),
            withdrawal: Withdrawal::default(),
            guard: Vec::new(),
            raid: None,
            all_hands: false,
            holders: Vec::new(),
            manning: Vec::new(),
            climbing: Vec::new(),
            off_walls: Vec::new(),
            wallwatch: Wallwatch::default(),
            mending: Vec::new(),
            regroup_until: 0,
            calm_from: 0,
            attack_from: None,
            contesting_since: None,
            heart_beaten: 0,
            raid_until: 0,
            attacked: false,
            approach: None,
            standing_off: false,
            invest_clock: None,
            ramp_site: None,
            gather_since: None,
            storming: None,
            mustered: None,
            no_dock: Vec::new(),
            besieged: false,
            posted: false,
            sallies: Vec::new(),
            sally_rest: 0,
            given_up: Vec::new(),
            orders: Orders::new(party, reaction_ticks, orders_per_minute),
            wants: Vec::new(),
            battle_wants: Vec::new(),
            scout: Scout::default(),
            raider: Raider::default(),
            creeper: Creeper::default(),
            pilgrim: Pilgrim::default(),
            saboteurs: Saboteurs::default(),
            fordwatch: Default::default(),
            crossings: Default::default(),
            loads: Default::default(),
            moats: Default::default(),
            belief: Vec::new(),
            odds: Vec::new(),
            wave: None,
        }
    }

    /// What the army is about now.
    pub fn errand(&self) -> Errand<'_> {
        Errand {
            goal: self.goal,
            battle: (self.battle.as_ref())
                .filter(|b| b.quiet_since.is_none())
                .map(|b| b.at),
            out: &self.out,
        }
    }

    /// The Captain of the battle under way.
    pub fn captain(&self) -> Option<&Captain> {
        self.battle.as_ref().map(|b| &b.captain)
    }

    /// Army orders sent so far.
    pub fn orders(&self) -> &Orders {
        &self.orders
    }

    /// Look, decide, and append the army's orders due now to `out`.
    pub fn tick(
        &mut self,
        c: &mut Ctx,
        s: &Sense,
        home: Option<Vec2>,
        out: &mut Vec<gc_sim::PlayerCommand>,
    ) {
        let party = s.party;
        let view = s.view;
        let thinks = self.think.due(party, s.now, THINK_TICKS);
        let due = self.look.due(party, s.now, LOOK_TICKS)
            || thinks
            || self.battle.as_ref().is_some_and(|b| s.now >= b.next_think);
        if !due {
            self.orders.release(s.now, out);
            return;
        }
        self.look.done(s.now, LOOK_TICKS);
        if self.rally.is_none()
            && let Some(home) = home
        {
            self.rally = Some(rally_point(s, home));
        }
        let fighters: Vec<&Seen> = view
            .regiments
            .iter()
            .filter(|r| r.owner == party && s.kit.is_fighter(r.unit) && !r.broken())
            .collect();
        if thinks {
            // In a Siege the army gathers at the front (see `siege_rally`).
            if let Some(home) = home.filter(|_| s.world.siege_view().is_some()) {
                self.rally = Some(siege_rally(s).unwrap_or_else(|| rally_point(s, home)));
            }
            // (A Siege's army gathers at the front whatever the river does.)
            if let Some(home) = home.filter(|_| s.world.siege_view().is_none())
                && let Some(note) = self.crossings.watch(s, home, &mut self.rally)
            {
                c.journal.note(s.now, note);
            }
            self.rally_off_the_plain(c, s, &fighters);
            let waiting = self.waiting(&fighters);
            self.scout.update(s, &fighters, &waiting, self.rally, home);
            // The raiders are called back to defend home, for a last stand,
            // and for a timing push (and not sent out as one nears).
            let push = last_stand(s).is_some() || s.push_phase() != PushPhase::None;
            let defends = matches!(self.goal, Goal::Defend(_));
            let recall = push || defends;
            let belief = &self.belief;
            let scout = self.scout.regiment();
            let army = fighters.iter().filter(|r| Some(r.handle) != scout).count();
            let waiting: Vec<&Seen> = waiting
                .into_iter()
                .filter(|r| Some(r.handle) != scout)
                .collect();
            for note in self
                .raider
                .update(s, army, &waiting, self.rally, recall, |o| {
                    super::enemy_name(belief, o)
                })
            {
                c.journal.note(s.now, note);
            }
            let waiting: Vec<&Seen> = waiting
                .into_iter()
                .filter(|r| !self.raider.regiments().contains(&r.handle))
                .collect();
            // Nor does a party set out for a camp as an attack falls due: the
            // army waited two minutes for it to come back.
            let due = (self.attack_from.filter(|_| self.goal == Goal::Gather))
                .is_some_and(|t| s.now + CREEP_BEFORE >= t && s.now < t + CREEP_AFTER);
            let creepers: &[&Seen] = if due { &[] } else { &waiting };
            for note in self.creeper.update(s, creepers, self.rally, recall) {
                c.journal.note(s.now, note);
            }
            let waiting: Vec<&Seen> = waiting
                .into_iter()
                .filter(|r| !self.creeper.regiments().contains(&r.handle))
                .collect();
            // One regiment on an errand isn't missed against a small raid.
            let recall = push || defends && self.all_hands;
            for note in self.pilgrim.update(s, &waiting, self.rally, recall) {
                c.journal.note(s.now, note);
            }
            let waiting: Vec<&Seen> = (waiting.into_iter())
                .filter(|r| !self.pilgrim.regiments().contains(&r.handle))
                .collect();
            if let Some(note) = (self.saboteurs).update(s, &waiting, self.rally, push || defends) {
                c.journal.note(s.now, note);
            }
        }
        // Neither the scout nor the raiders are part of the army: no wave,
        // battle or attack counts them or sends them anywhere.
        let lent = self.lent();
        let army: Vec<&Seen> = fighters
            .iter()
            .copied()
            .filter(|r| !lent.contains(&r.handle))
            .collect();
        self.out.retain(|h| army.iter().any(|r| r.handle == *h));
        // A besieger's siege engines hurt no regiment: they keep at the
        // walls (see `siege_works`) and out of the Captain's battles. So does
        // one out of the fight and too cut up to be any use in it, on its
        // way to refill.
        let spent = |r: &Seen| {
            r.strength() < MEND_OUT_BELOW && !r.engaged && self.mending.contains(&r.handle)
        };
        let fighting: Vec<&Seen> = (army.iter().copied())
            .filter(|r| !siege_engine(s, r) && !self.passes_by(r) && !spent(r))
            .collect();
        if fighting.is_empty() {
            self.battle = None;
        } else {
            self.battle(c, s, &fighting);
        }
        // (A battle just over makes it due at once.)
        if self.think.due(party, s.now, THINK_TICKS) {
            self.think.done(s.now, THINK_TICKS);
            self.wants.clear();
            self.decide(c, s, &army, home);
            // The Captain has those in the battle (in a lull too: the army
            // waits a moment to see if the enemy comes back).
            let held: Vec<RegimentHandle> = (self.battle.iter())
                .flat_map(|b| b.view.regiments.iter())
                .filter(|r| r.owner == party && !self.passes_by(r))
                .map(|r| r.handle)
                .collect();
            self.wants.retain(|w| !held.contains(&w.regiment));
            self.scout.steer(s, self.rally, &mut self.wants);
            self.raider.steer(s, &mut self.wants);
            self.creeper.steer(s, &mut self.wants);
            self.pilgrim.steer(s, &mut self.wants);
            self.saboteurs.steer(s, &mut self.wants);
            menders::steer(s, &army, &self.out, self.rally, &mut self.wants);
            self.weigh_loads(c, s);
            for note in self.fordwatch.watch(s, c.crests, &mut self.wants) {
                c.journal.note(s.now, note);
            }
            // (The Captain's get clear in the battle, but nobody runs it in
            // a lull.)
            let lull = (self.battle.as_ref()).is_some_and(|b| b.quiet_since.is_some());
            let free = |r: &Seen| lull || !held.contains(&r.handle);
            get_clear(s, view, c.crests, free, &mut self.wants);
            self.orders.decide(view, &mut self.wants);
        }
        self.orders.release(s.now, out);
    }

    /// Keep siege engines and heavies the way over the river won't bear out
    /// of the wave (see [`super::loads`]), or call the attack off for them.
    fn weigh_loads(&mut self, c: &mut Ctx, s: &Sense) {
        let Some(rally) = self.rally else { return };
        let waits = self.goal.is_out();
        let verdict = (self.loads).watch(s, &self.out, rally, waits, &mut self.wants);
        let note = match verdict {
            Verdict::On(note) => note,
            Verdict::Without(left, note) => {
                let soldiers: u32 = (left.iter())
                    .filter_map(|&h| s.view.get(h))
                    .map(|r| u32::from(r.models))
                    .sum();
                self.set_out_with = self.set_out_with.saturating_sub(soldiers);
                self.out.retain(|h| !left.contains(h));
                Some(note)
            }
            Verdict::Off(note) => {
                if let Goal::Attack(at) = self.goal {
                    self.given_up.push((at, s.now + GIVE_UP_TICKS));
                }
                self.goal = Goal::Gather;
                self.regroup_until = s.now + REGROUP_TICKS;
                self.out.clear();
                self.wants.clear();
                Some(note)
            }
        };
        if let Some(note) = note {
            c.journal.note(s.now, note);
        }
    }

    /// A rally point on a floodplain a Major flood is coming down on moves
    /// to the nearest dry ground beside it (docs/39, section 5), and the
    /// army waiting there with it.
    fn rally_off_the_plain(&mut self, c: &mut Ctx, s: &Sense, fighters: &[&Seen]) {
        let Some(rally) = self.rally else { return };
        let eyes = fighters.iter().map(|r| r.pos);
        let flood = crate::river::plain_flood(s.world, rally, s.river, eyes);
        let enemy = |o| s.view.rival(s.party, o);
        let dam = flood
            .is_none()
            .then(|| crate::river::enemy_dam_above(s.world, rally, s.river, enemy))
            .flatten();
        if flood.is_none() && dam.is_none() {
            return;
        }
        let Some(dry) = crate::river::off_the_plain(s.world, s.terrain, rally, RALLY_DRY_REACH)
        else {
            return;
        };
        self.rally = Some(dry);
        let note = match flood {
            Some(band) => {
                let flood = crate::river::flood_name(band, false);
                format!("Off the floodplain: {flood} is coming down the river")
            }
            None => "Their dam holds a full reservoir above our fields: keeping off the floodplain"
                .to_string(),
        };
        c.journal.note(s.now, note);
    }

    /// The regiments it has lent out of the army: its scout, raiders,
    /// creepers, pilgrim and saboteurs.
    fn lent(&self) -> Vec<RegimentHandle> {
        let raiders = self.raider.regiments().iter().copied();
        let creepers = self.creeper.regiments().iter().copied();
        let pilgrim = self.pilgrim.regiments().iter().copied();
        let saboteurs = self.saboteurs.regiments().iter().copied();
        (self.scout.regiment().into_iter())
            .chain(raiders)
            .chain(creepers)
            .chain(pilgrim)
            .chain(saboteurs)
            .collect()
    }

    /// Whether `r` passes every battle by: on its way home from a lost
    /// fight, or to a raid it is to see off.
    fn passes_by(&self, r: &Seen) -> bool {
        matches!(self.goal, Goal::Withdraw(_)) && self.out.contains(&r.handle)
            || (self.raid).is_some_and(|at| r.pos.distance(at) > BATTLE_REACH)
                && self.guard.contains(&r.handle)
    }

    /// The fighters standing at the rally point with nothing to do: not
    /// out on an attack, not holding the Heart, not raiding, not in a
    /// battle.
    fn waiting<'a>(&self, fighters: &[&'a Seen]) -> Vec<&'a Seen> {
        let Some(rally) = self.rally else {
            return Vec::new();
        };
        if self.battle.is_some() {
            return Vec::new();
        }
        fighters
            .iter()
            .copied()
            .filter(|r| {
                !self.out.contains(&r.handle)
                    && !self.holders.contains(&r.handle)
                    && !self.raider.regiments().contains(&r.handle)
                    && !self.creeper.regiments().contains(&r.handle)
                    && !self.pilgrim.regiments().contains(&r.handle)
                    && !self.saboteurs.regiments().contains(&r.handle)
                    && !r.engaged
                    && r.pos.distance(rally) <= WAITING
            })
            .collect()
    }

    /// Start, run or end a battle where enemies come near `army`: those
    /// free to fight.
    fn battle(&mut self, c: &mut Ctx, s: &Sense, army: &[&Seen]) {
        let view = s.view;
        let party = s.party;
        // For a last stand it leaves any fight away from the objective.
        let stand = last_stand(s);
        // A Siege's defender fights at its works and no further: chasing a
        // beaten attacker to its camp, it gave its walls up and won by
        // keeping the attackers in their own base. (The ground it is out to
        // retake counts as its own; a last stand has its own limit.)
        let line: Option<Vec<Vec2>> = (s.defending() && stand.is_none()).then(|| {
            let retaking = match self.goal {
                Goal::Heart(at) => Some(at),
                _ => None,
            };
            (held_ground(s).map(|h| v2(h.at)).chain(retaking)).collect()
        });
        let there = |p: Vec2| {
            stand.is_none_or(|at| p.distance(at) <= BATTLE_REACH)
                && (line.as_ref()).is_none_or(|l| l.iter().any(|at| p.distance(*at) <= LEASH))
        };
        if self.battle.as_ref().is_some_and(|b| !there(b.at)) {
            self.battle = None;
        }
        let near = |p: Vec2| there(p) && army.iter().any(|r| r.pos.distance(p) <= ENGAGE);
        let mut foes: Vec<&Seen> = view
            .regiments
            .iter()
            .filter(|r| is_foe(s, r) && !r.broken() && near(r.pos))
            .collect();
        // One battle at a time: the enemies about the one nearest the army.
        let mid = centroid(army);
        if let Some(first) = foes
            .iter()
            .min_by(|a, b| a.pos.distance(mid).total_cmp(&b.pos.distance(mid)))
            .map(|r| r.pos)
        {
            foes.retain(|r| r.pos.distance(first) <= BATTLE_REACH);
        }
        if self.battle.is_none() {
            if foes.is_empty() {
                return;
            }
            c.journal
                .note(s.now, "Enemies close: forming for battle".to_string());
            self.battle = Some(Battle {
                captain: Captain::new(),
                view: Perception::new(),
                at: centroid(&foes),
                quiet_since: None,
                next_think: s.now,
            });
        }
        let Some(b) = self.battle.as_mut() else {
            return;
        };
        // Standing off from walls while its siege kit works, it fights who
        // comes out to it but doesn't go at the walls (see `siege_approach`).
        b.captain
            .press(!matches!(self.goal, Goal::Gather) && !self.standing_off);
        if stand.is_some() {
            b.captain.stand_to_the_last();
        }
        if foes.is_empty() {
            b.quiet_since.get_or_insert(s.now);
        } else {
            b.quiet_since = None;
            b.at = centroid(&foes);
        }
        if b.quiet_since.is_some_and(|t| s.now >= t + QUIET_TICKS) {
            c.journal
                .note(s.now, "No enemy near: marching on".to_string());
            self.battle = None;
            self.think.hurry();
            return;
        }
        // Nobody to fight for a moment: it waits to see if they come back.
        if s.now < b.next_think || foes.is_empty() {
            return;
        }
        b.next_think = s.now + c.knobs.think_ticks.max(1);
        // The regiments of the army about the enemy, and whoever else
        // stands there; the rest of the army goes on as the Marshal says.
        let at = b.at;
        let holders = &self.holders;
        let manning = &self.manning;
        let wallwatch = &self.wallwatch;
        let free = |r: &Seen| {
            army.iter().any(|a| a.handle == r.handle)
                && !holders.contains(&r.handle)
                && !manning.iter().any(|m| m.0 == r.handle)
                && !wallwatch.holds(r.handle)
                && !(walls::uses(s) && walls::on_enemy_wall(s, r.handle))
        };
        // At a base it attacks, a few enemies (fresh from its barracks, say)
        // don't hold up a far bigger army: those nearest them, enough to
        // beat them, fight, and the rest go on knocking the base down. Its
        // whole army fighting every regiment as it came out left the base
        // standing to the end of the match.
        let mut ours: Vec<&Seen> = army
            .iter()
            .copied()
            .filter(|r| free(r) && r.pos.distance(at) <= BATTLE_REACH)
            .collect();
        let theirs = s.kit.supply_of(foes.iter().copied());
        let sent: Option<Vec<RegimentHandle>> = (matches!(self.goal, Goal::Attack(_))
            && theirs > 0.0
            && s.kit.supply_of(ours.iter().copied()) >= OVERWHELM * theirs)
            .then(|| {
                ours.sort_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
                let mut supply = 0.0;
                ours.iter()
                    .enumerate()
                    .take_while(|&(i, r)| {
                        let more = i < SENT_FEWEST || supply < SENT_SHARE * theirs;
                        supply += s.kit.supply_of([*r]);
                        more
                    })
                    .map(|(_, r)| r.handle)
                    .collect()
            });
        view.subset(&mut b.view, |r| {
            let fights = if r.owner == party {
                free(r) && sent.as_ref().is_none_or(|h| h.contains(&r.handle))
            } else {
                // In a Siege a worker mending the works or building a ramp
                // under the fight is fair game: left alone, it undoes what
                // the siege kit knocks down.
                !s.kit.all_workers.contains(&r.unit)
                    || s.world.siege_view().is_some() && s.world.building_target(r.handle).is_some()
            };
            fights && r.pos.distance(at) <= BATTLE_REACH
        });
        b.view.towers = if s.plan.minds_towers {
            spymaster::towers_about(s, at, 0.5 * BATTLE_REACH)
        } else {
            Vec::new()
        };
        self.battle_wants.clear();
        // Every army in a Conquest battle is about this one fight: the team
        // rules for a field of several armies (letting two others fight
        // first) are for a Field Battle.
        let knobs = Knobs {
            team_play: false,
            ..*c.knobs
        };
        // Ground an enemy's loaded dam could send its flood over: no place
        // for the line to stand.
        let rivers = s.world.flood().rivers();
        let threatened = (0..rivers.dams().len()).any(|k| rivers.dam_loaded(k));
        let low_ground = |p: Vec2| {
            let enemy = |o| view.rival(party, o);
            crate::river::enemy_dam_above(s.world, p, s.river, enemy).is_some()
        };
        let mut ctx = Ctx {
            view: &b.view,
            terrain: c.terrain,
            party,
            knobs: &knobs,
            persona: c.persona,
            rng: &mut *c.rng,
            journal: &mut *c.journal,
            next_slip: &mut *c.next_slip,
            crests: c.crests,
            low_ground: threatened.then_some(&low_ground),
        };
        b.captain.think(&mut ctx, &mut self.battle_wants);
        get_clear(s, &b.view, c.crests, |_| true, &mut self.battle_wants);
        self.orders.decide(&b.view, &mut self.battle_wants);
    }

    /// Choose the army's goal and march it there.
    fn decide(&mut self, c: &mut Ctx, s: &Sense, army: &[&Seen], home: Option<Vec2>) {
        let Some(rally) = self.rally else { return };
        self.given_up.retain(|&(_, until)| s.now < until);
        // Only an attack is weighed as it goes (see `fight_is_lost`): the
        // next one starts afresh.
        if !self.goal.is_out() {
            self.withdrawal.at_ease();
        }
        // It sets out once its wave is gathered, or with what it has when
        // its supply is full and waiting gains nothing.
        let have = s.kit.supply_of(army.iter().copied());
        let want = self.wave_size(s, c.persona);
        let enough = have >= FIRST_WAVE;
        // Before a timing push it holds the army back while it arms; at
        // the push it goes with everything it has.
        let first = |pressing| {
            // A Siege is on from its first moment. (A mind that takes over
            // in mid-match has nothing overdue.)
            if s.world.siege_view().is_some() {
                s.now
            } else {
                (s.plan.pace.first_attack(c.persona, pressing)).max(s.now)
            }
        };
        let pressing = s.plan.early.first_wave.is_some();
        let mut attack_from = self.attack_from.unwrap_or_else(|| first(pressing));
        if pressing && !self.attacked && self.attack_from.is_some() {
            // Its scouts have found something to punish since.
            attack_from = attack_from.min(first(true));
        }
        if self.goal.is_out() {
            // The next one is due from when this one ends.
            attack_from = attack_from.max(s.now);
        }
        self.attack_from = Some(attack_from);
        // How long an attack has been due, minutes.
        let waited = s.now.saturating_sub(attack_from) as f32 / (60 * TICKS_PER_SECOND) as f32;
        let phase = s.push_phase();
        let (holding, pushing) = (phase == PushPhase::Arming, phase == PushPhase::Due);
        // A besieger takes open ground with a first wave's worth. Ground the
        // enemy holds it storms with most of the army its supply allows,
        // gathered first, or with what it has once it has waited long: fed
        // in a few regiments at a time, it lost the army several times over
        // and never took a wall.
        let want = if s.besieging() {
            besieging_wave(s, waited)
        } else {
            // One long overdue goes with less.
            let less = if self.attacked || pressing {
                WAVE_PER_MINUTE
            } else {
                FIRST_PER_MINUTE
            };
            want * (1.0 - less * waited).max(LEAST_WAVE)
        };
        let ready =
            (have >= want || (capped(s) && have >= FIRST_WAVE)) && !holding || pushing && enough;
        self.belief = spymaster::beliefs(s);
        // Those on its walls stay there when the rest go to retake ground.
        let free: Vec<&Seen> = (army.iter().copied())
            .filter(|r| !(self.posted && self.mans(r.handle)))
            .collect();
        self.wave = Some((have.round() as u32, want.ceil() as u32, ready));
        // Armies brawling on the Heart and nobody holding it long is a
        // stalemate (games of four or more): an army that has fought for it
        // a long while, or been beaten back from it, goes to break a base
        // instead with what it has, or to find one on a big map where it
        // has seen none, and leaves the Heart be until it is back.
        if we_hold_heart(s) || !ground(s).is_some_and(|h| h.open) {
            self.contesting_since = None;
        }
        let beaten_enough = || {
            if spymaster::enemies(s).len() >= 2 {
                HEART_BEATEN_MANY
            } else {
                HEART_BEATEN
            }
        };
        // The raid is not decided while the army defends its buildings (see
        // `Marshal::heart_stalemate`). An army on the Heart is not called
        // home by enemies at an outlying building, but a raid is: one set
        // off with such a threat about turns to the defence below, which
        // keeps the building rather than leaving it to fall.
        // A Siege has no Heart to leave: its ground is the whole of the
        // fight, and a besieger off to find a base gives the clock away.
        if enough
            && !holding
            && s.world.siege_view().is_none()
            && self.heart_stalemate(s.now, beaten_enough)
            && let Some((t, note)) = raid_target(self.open_buildings(s), s, centroid(army))
                .map(|t| (t, "going to break a base"))
                .or_else(|| {
                    self.target(s, centroid(army))
                        .map(|t| (t, "going to find a base"))
                })
        {
            c.journal
                .note(s.now, format!("The Heart is a stalemate: {note}"));
            self.contesting_since = None;
            self.heart_beaten = 0;
            self.raid_until = s.now + RAID_TICKS;
            self.goal = Goal::Attack(t);
            self.out = army.iter().map(|r| r.handle).collect();
            self.set_out_with = army.iter().map(|r| u32::from(r.models)).sum();
        }
        let raiding = s.now < self.raid_until;
        // A Siege's defender that has lost the last objective loses the
        // Siege in moments: everything it has left goes for it, with no
        // wave to wait for and nothing at home worth staying for.
        let last_stand = last_stand(s).is_some();
        // Enemies at its buildings, and whether they keep the army home.
        let threat = threat_to_home(s, army, home).filter(|_| !last_stand);
        // A raid while the army is off on an attack is a guard's to see
        // off: the attack goes on.
        let raid = (threat.as_ref()).filter(|t| self.leaves_to_a_guard(s, t, have));
        self.post_guard(c, s, army, raid);
        // Nor does a beaten army on its way home turn to defend an outlying
        // building: those who beat it are at its heels.
        let beaten = matches!(self.goal, Goal::Withdraw(_));
        self.all_hands = (threat.as_ref()).is_some_and(|t| t.supply >= ALL_HANDS * have);
        let threat = threat
            .filter(|t| t.serious && self.raid.is_none())
            .filter(|t| t.at_home || !beaten)
            .map(|t| (t.at, t.at_home));
        // The Heart as this look weighs it (a raid leaves it be, see
        // `HeartNow::see`), worked out when first asked for.
        let seen_heart = OnceCell::new();
        let heart_now = || *seen_heart.get_or_init(|| HeartNow::see(s, raiding));
        let on_heart = matches!(self.goal, Goal::Heart(_));
        if let Some(threat) = keeps_home(threat, on_heart, ready, heart_now) {
            if !matches!(self.goal, Goal::Defend(_)) {
                c.journal.note(
                    s.now,
                    "Enemies at our buildings: going to defend".to_string(),
                );
                if self.calls.drop_it() {
                    self.calls
                        .answer((s.party, s.now), c.persona, &Say::TurningBack, None);
                }
            }
            self.goal = Goal::Defend(threat);
            self.calm_from = s.now + CALM * TICKS_PER_SECOND;
            self.out = army.iter().map(|r| r.handle).collect();
        } else if matches!(self.goal, Goal::Defend(_)) {
            self.goal = Goal::Gather;
            self.out.clear();
        }
        let soldiers = |hs: &[RegimentHandle]| -> u32 {
            hs.iter()
                .filter_map(|h| s.view.get(*h))
                .map(|r| u32::from(r.models))
                .sum()
        };
        if let Some(call) = self.calls.take() {
            self.answer(c, s, army, have, call);
        }
        let held_by_us = |at: Vec2| holds_ground(s, at);
        match self.goal {
            Goal::Heart(at) if s.besieging() && !held_by_us(at) => self.storming = Some(at),
            Goal::Heart(_) => {}
            _ => self.storming = None,
        }
        if self.goal != Goal::Gather {
            self.gather_since = None;
        }
        match self.goal {
            Goal::Gather => {
                // Beaten back, it gathers a while before going again; and it
                // goes to stop an enemy on the Heart only with an army. Two
                // enemies brawling for it are left to wear each other down
                // while it breaks a base: four armies piling onto the Heart
                // and none holding it never ends.
                let regrouped = s.now >= self.regroup_until;
                // Its own attacks come at its level's pace; it answers an
                // enemy's hold on the Heart whenever it can.
                let due = pushing || s.now >= attack_from || s.world.siege_view().is_some();
                let heart = heart_now().to_take.filter(|&at| {
                    last_stand && !army.is_empty()
                        || regrouped
                            && if heart_now().enemy_holds {
                                ready || enough
                            } else {
                                ready && due && !brawl_at_heart(s)
                            }
                            && dares_retake(s, &free, at)
                });
                let ready = ready && regrouped && due && s.now >= self.calm_from;
                // A besieger with ground to take goes for nothing else, and
                // sets out for it with its allies, each army gathered (see
                // `together`), or once it has waited long enough: an attack
                // on a building set out without waiting, then turned for
                // the ground.
                let ground_only = s.besieging() && heart_now().to_take.is_some();
                let heart = match heart {
                    Some(at) if ground_only && !together(s, army, at, rally) => {
                        let since = *self.gather_since.get_or_insert(s.now);
                        (s.now >= since + GATHER_MOST).then_some(at)
                    }
                    heart => {
                        self.gather_since = None;
                        heart
                    }
                };
                let seep =
                    seep_to_take(s).filter(|_| !ground_only && regrouped && (ready || enough));
                let set_out = match (heart, seep) {
                    (Some(h), _) => Some((
                        Goal::Heart(h),
                        format!(
                            "Going to take {} with {} regiments",
                            ground_name(s, "the Titan's Heart"),
                            army.len()
                        ),
                    )),
                    (None, Some(at)) => Some((
                        Goal::Seep(at),
                        format!(
                            "The ground shakes: going to hold the Bloodseep with {} regiments",
                            army.len()
                        ),
                    )),
                    // A defender keeps to its works: it has no camp to
                    // raid that ends a Siege (see `siege_rally`).
                    (None, None) if ready && !s.defending() && !ground_only => self
                        .attack_plan(s, c.persona, army, waited)
                        .map(|(t, note)| (Goal::Attack(t), note)),
                    (None, None) => None,
                };
                if let Some((goal, note)) = set_out {
                    self.gather_since = None;
                    self.out = army.iter().map(|r| r.handle).collect();
                    self.set_out_with = soldiers(&self.out);
                    if matches!(goal, Goal::Heart(_)) {
                        self.contesting_since.get_or_insert(s.now);
                    }
                    self.attacked = true;
                    self.goal = goal;
                    c.journal.note(s.now, note);
                    if let Some(at) = goal.place() {
                        self.tell_allies(c, s, at);
                    }
                }
            }
            Goal::Seep(at) => {
                let lost = self.fight_is_lost(s, army);
                if cost_too_much(&self.out, soldiers(&self.out), self.set_out_with) {
                    self.fall_back(c, s, rally, "Beaten at the Bloodseep: falling back");
                } else if lost {
                    self.fall_back(c, s, rally, DRAWING_OFF);
                } else if seep_to_take(s) != Some(at) {
                    // Held long enough for the workers to come: home.
                    self.goal = Goal::Gather;
                    self.out.clear();
                }
            }
            Goal::Attack(_) | Goal::Heart(_) => {
                // A besieger keeps ground its side holds while any of its
                // army stands on it, fed from its forward camp: falling
                // back from it handed it to the defenders, and the same
                // fight came again.
                let keeping = match self.goal {
                    Goal::Heart(at) if s.besieging() => {
                        held_by_us(at)
                            && (self.out.iter().filter_map(|h| s.view.get(*h)))
                                .any(|r| r.pos.distance(at) <= HEART_SCREEN)
                    }
                    _ => false,
                };
                // Nor does a last stand end while any of it stands.
                let left = soldiers(&self.out);
                let lost = self.fight_is_lost(s, army);
                if !(keeping || last_stand && left > 0)
                    && cost_too_much(&self.out, left, self.set_out_with)
                {
                    let note = "The attack has cost too much: falling back";
                    self.fall_back(c, s, rally, note);
                } else if lost && !(keeping || last_stand || heart_alarm(s, heart_holder(s))) {
                    self.fall_back(c, s, rally, DRAWING_OFF);
                } else if let Goal::Heart(at) = self.goal
                    && self.storming == Some(at)
                    && heart_now().to_take != Some(at)
                    && held_by_us(at)
                {
                    // A besieger that has taken its ground gathers there
                    // (its rally moves up to it, and its forward camp)
                    // before it sets out for the next: going straight on
                    // with what was left, it was beaten at the next and
                    // the defenders took the ground back behind it.
                    c.journal.note(
                        s.now,
                        format!("Took {}: gathering there", ground_name_at(s, at)),
                    );
                    self.goal = Goal::Gather;
                    self.out.clear();
                } else if let Some(heart) = heart_now().to_take.filter(|&h| {
                    // A Siege's defender that has retaken ground goes on to
                    // the next only on the odds it went out on (see
                    // `dares_retake`).
                    (matches!(self.goal, Goal::Heart(_)) || heart_comes_first(s, heart_now()))
                        && (self.goal == Goal::Heart(h) || dares_retake(s, &free, h))
                }) {
                    if !matches!(self.goal, Goal::Heart(_)) {
                        let note = if heart_now().enemy_holds {
                            format!(
                                "They hold {}: going to take it back",
                                ground_name(s, "the Heart")
                            )
                        } else {
                            format!(
                                "Our army is near its fullest: going to hold {}",
                                ground_name(s, "the Heart")
                            )
                        };
                        c.journal.note(s.now, note);
                    }
                    self.contesting_since.get_or_insert(s.now);
                    self.goal = Goal::Heart(heart);
                } else if matches!(self.goal, Goal::Heart(_)) {
                    // Ours now, or shut: back to gathering.
                    if !we_hold_heart(s) {
                        self.goal = Goal::Gather;
                        self.out.clear();
                    }
                } else {
                    let mid = centroid_of(s.view, &self.out).unwrap_or(rally);
                    // It keeps on at the building it marches on while that
                    // stands: picked afresh each think, the target flipped
                    // between enemies as its focus did, and the army went
                    // to and fro between them.
                    let standing = |at: Vec2| {
                        self.open_buildings(s)
                            .iter()
                            .any(|b| b.at.distance(at) <= 1.0)
                    };
                    let t = match self.goal {
                        Goal::Attack(at) if standing(at) => Some(at),
                        _ => raiding
                            .then(|| raid_target(self.open_buildings(s), s, mid))
                            .flatten()
                            .or_else(|| self.target(s, mid)),
                    };
                    // A Tremor nearer than what it marches on turns it to
                    // hold the Bloodseep, unless an ally asked for this
                    // attack.
                    let seep = seep_to_take(s)
                        .filter(|_| !self.calls.in_hand(s.now))
                        .filter(|&at| t.is_none_or(|t| at.distance(mid) < t.distance(mid)));
                    match (seep, t) {
                        (Some(at), _) => {
                            c.journal.note(
                                s.now,
                                "The ground shakes nearer than our target: going to hold the Bloodseep"
                                    .to_string(),
                            );
                            self.goal = Goal::Seep(at);
                        }
                        (None, Some(t)) => self.goal = Goal::Attack(t),
                        (None, None) => {
                            c.journal
                                .note(s.now, "Nothing left to find: coming home".to_string());
                            self.goal = Goal::Gather;
                            self.out.clear();
                            self.scouted.clear();
                        }
                    }
                }
            }
            Goal::Aid(at) => {
                let left = soldiers(&self.out);
                self.stand_by(c, s, army, rally, (at, left));
            }
            Goal::Withdraw(_) => {
                // Those back at the rally point are the army again.
                self.out
                    .retain(|h| (s.view.get(*h)).is_some_and(|r| !withdraw::home(r, rally)));
                // (Everything it has left goes on a last stand, wherever it is.)
                self.goal = if last_stand || self.out.is_empty() || self.withdrawal.over(s.now) {
                    self.out.clear();
                    Goal::Gather
                } else {
                    Goal::Withdraw(rally)
                };
            }
            Goal::Defend(_) => {}
        }
        if matches!(self.goal, Goal::Gather | Goal::Withdraw(_)) {
            self.calls.drop_it();
        }
        // Those short of soldiers at home refill first, and neither wait at
        // the rally point nor join an attack till they are full.
        self.pick_mending(s, army);
        // Those out march on the goal; the rest wait at the rally point,
        // and join an attack once there are enough of them, or a last stand
        // as they come.
        let waiting: Vec<&Seen> = army
            .iter()
            .copied()
            .filter(|r| !self.out.contains(&r.handle) && !self.mending.contains(&r.handle))
            .filter(|r| !self.guard.contains(&r.handle) && !self.loads.left(r.handle))
            .filter(|r| !(self.posted && self.mans(r.handle)))
            .collect();
        if self.goal.is_out()
            && (last_stand
                || waiting.len() >= REINFORCE
                    && waiting.iter().all(|r| r.pos.distance(rally) <= WAITING))
        {
            self.out.extend(waiting.iter().map(|r| r.handle));
            self.set_out_with += waiting.iter().map(|r| u32::from(r.models)).sum::<u32>();
            // Its losses don't count against what it does next.
            if last_stand {
                self.set_out_with = soldiers(&self.out);
            }
        } else if matches!(self.goal, Goal::Attack(_) | Goal::Heart(_)) {
            // A besieger's engines set out for the walls as they come:
            // they wait for no wave (see `siege_works`).
            for r in waiting.iter().filter(|r| siege_engine(s, r)) {
                self.out.push(r.handle);
                self.set_out_with += u32::from(r.models);
            }
        }
        for note in self.wallwatch.look(s, army, home, &mut self.orders) {
            c.journal.note(s.now, note);
        }
        // (Those who fell back to another wall man that one.)
        self.manning.retain(|m| !self.wallwatch.falls_back(m.0));
        let back = self.wallwatch.back(s).into_iter();
        self.manning.extend(back.map(|(h, tile)| (h, tile, s.now)));
        self.man_walls(s, army, home);
        self.wallwatch.steer(s, &mut self.wants, &mut self.orders);
        if let Some(note) = self.sally(s, army, rally) {
            c.journal.note(s.now, note);
        }
        if let Some(at) = self.raid {
            let guard: Vec<&Seen> = (army.iter().copied())
                .filter(|r| self.guard.contains(&r.handle) && !self.mans(r.handle))
                .collect();
            let face = (at - centroid(&guard)).normalize_or(Vec2::Y);
            march_at(s, &guard, at, face, &mut self.wants, 5, true, PRESSING);
        }
        let (going, staying): (Vec<&Seen>, Vec<&Seen>) = army
            .iter()
            .filter(|r| !self.guard.contains(&r.handle))
            .filter(|r| !self.mans(r.handle) && !self.mending.contains(&r.handle))
            .filter(|r| !self.sallies.iter().any(|x| x.0 == r.handle))
            .partition(|r| self.out.contains(&r.handle));
        let face = home.map_or(Vec2::Y, |h| (rally - h).normalize_or(Vec2::Y));
        // Those up on an enemy's wall see to its gate.
        let going = match self.goal {
            Goal::Attack(at) | Goal::Heart(at) => {
                storm::up_there(s, &going, (at, AT_TARGET * 2.0), &mut self.wants)
            }
            _ => going,
        };
        self.send_to_reinforce(s, army);
        march(s, &staying, rally, face, &mut self.wants, 1, false);
        if !matches!(self.goal, Goal::Heart(_)) {
            self.holders.clear();
            self.standing_off = false;
        }
        if !matches!(self.goal, Goal::Attack(_)) {
            self.climbing.clear();
        }
        if !matches!(self.goal, Goal::Attack(_) | Goal::Heart(_)) {
            self.approach = None;
        }
        if !self.besieged && !matches!(self.goal, Goal::Attack(_) | Goal::Defend(_)) {
            self.off_walls.clear();
        }
        match self.goal {
            Goal::Gather => {}
            Goal::Withdraw(to) => {
                // One caught again as it backs out is told to again.
                for r in going.iter().filter(|r| r.engaged && !r.falling_back) {
                    self.orders.forget_landed(r.handle, s.now);
                }
                withdraw::steer(s, &going, to, &mut self.wants);
            }
            Goal::Defend(at) => {
                let mid = centroid(&going);
                march(
                    s,
                    &going,
                    at,
                    (at - mid).normalize_or(face),
                    &mut self.wants,
                    2,
                    true,
                );
            }
            Goal::Heart(at) => self.hold_heart(s, &going, at),
            // An attack-move: it fights whoever contests the seep, or
            // troubles its ally.
            Goal::Seep(at) | Goal::Aid(at) => {
                let mid = centroid(&going);
                let face = (at - mid).normalize_or(face);
                march(s, &going, at, face, &mut self.wants, 2, true);
            }
            Goal::Attack(at) => {
                let mid = centroid(&going);
                // There once its middle is, or its van: a big army crowds
                // round a base in a corner and its middle may never get
                // close.
                let mut there = mid.distance(at) <= AT_TARGET
                    || going.iter().any(|r| r.pos.distance(at) <= AT_TARGET / 2.0);
                if there {
                    // At the building now: a march back to it later starts
                    // its count afresh.
                    self.approach = None;
                } else if !going.is_empty() {
                    let d = mid.distance(at);
                    let fighting = self.battle.is_some();
                    let since = no_nearer_since(&mut self.approach, at, d, fighting, s.now);
                    let stuck = s.now >= since + STUCK_TICKS;
                    there = stuck && d <= AT_TARGET * 2.0;
                    if stuck && (!there || s.now >= since + 2 * STUCK_TICKS) {
                        self.given_up.push((at, s.now + GIVE_UP_TICKS));
                        self.approach = None;
                        there = false;
                    }
                }
                if !there {
                    // A plain march: as an attack-move, a wave turned on
                    // every defender it met short of the base and six-player
                    // games stalled (none ended in 120 minutes).
                    march(
                        s,
                        &going,
                        at,
                        (at - mid).normalize_or(face),
                        &mut self.wants,
                        3,
                        false,
                    );
                } else {
                    self.knock_down(s, &going, at, s.now < self.raid_until);
                }
            }
        }
    }

    /// Whether the raid `t` is small enough, and the army (worth `have`
    /// supply) far enough off on an attack, for a guard to see it off.
    fn leaves_to_a_guard(&self, s: &Sense, t: &Threat, have: f32) -> bool {
        s.plan.guards
            && self.goal.is_out()
            && t.supply <= GUARD_MOST * have
            && centroid_of(s.view, &self.out).is_some_and(|at| at.distance(t.at) >= GUARD_FROM)
    }

    /// Keep a guard worth [`GUARD_ODDS`] times the raiders on `raid`, if
    /// there is one: those nearest, taken off the attack if need be, but
    /// not out of a battle elsewhere.
    fn post_guard(&mut self, c: &mut Ctx, s: &Sense, army: &[&Seen], raid: Option<&Threat>) {
        self.raid = raid.map(|t| t.at);
        let Some(t) = raid else {
            self.guard.clear();
            return;
        };
        let first = self.guard.is_empty();
        self.guard.retain(|h| army.iter().any(|r| r.handle == *h));
        let posted = (army.iter().copied()).filter(|r| self.guard.contains(&r.handle));
        let mut supply = s.kit.supply_of(posted);
        let elsewhere = (self.battle.as_ref()).filter(|b| b.at.distance(t.at) > BATTLE_REACH);
        let mut fresh: Vec<&Seen> = (army.iter().copied())
            .filter(|r| !self.guard.contains(&r.handle) && !self.holders.contains(&r.handle))
            .filter(|r| !r.engaged && r.strength() >= MEND_OUT_BELOW && !siege_engine(s, r))
            .filter(|r| elsewhere.is_none_or(|b| b.view.get(r.handle).is_none()))
            .collect();
        fresh.sort_by(|a, b| a.pos.distance(t.at).total_cmp(&b.pos.distance(t.at)));
        for r in fresh {
            if supply >= GUARD_ODDS * t.supply {
                break;
            }
            supply += s.kit.supply_of([r]);
            self.guard.push(r.handle);
            if self.out.contains(&r.handle) {
                self.out.retain(|h| *h != r.handle);
                self.set_out_with = self.set_out_with.saturating_sub(u32::from(r.models));
            }
        }
        if first && !self.guard.is_empty() {
            let note = "Raiders at our buildings: sending a guard, the attack goes on";
            c.journal.note(s.now, note.to_string());
        }
    }

    /// An attack is called off, `note` says why: those out on it go home,
    /// if its level knows to (see [`withdraw`]), and nobody sets out again
    /// for a while.
    fn fall_back(&mut self, c: &mut Ctx, s: &Sense, rally: Vec2, note: &str) {
        c.journal.note(s.now, note.to_string());
        if matches!(self.goal, Goal::Heart(_)) {
            self.heart_beaten = self.heart_beaten.saturating_add(1);
        }
        self.regroup_until = s.now + REGROUP_TICKS;
        self.attack_from = Some(s.now + s.plan.pace.rest());
        if draws_off(s) {
            self.goal = Goal::Withdraw(rally);
            self.withdrawal.start(s.now);
        } else {
            self.goal = Goal::Gather;
            self.out.clear();
        }
    }

    /// Whether the fight those out on its attack are in, away from home,
    /// is lost (see [`Withdrawal::lost`]): its men and its allies' about it
    /// against the enemies and the towers there. (A guard's fight with
    /// raiders is not the attack's, nor is that of a few ahead of the rest:
    /// see [`most_are_at`].)
    fn fight_is_lost(&mut self, s: &Sense, army: &[&Seen]) -> bool {
        let away = |at: Vec2| self.rally.is_none_or(|r| r.distance(at) > BATTLE_REACH);
        let out = || self.out.iter().filter_map(|h| s.view.get(*h));
        let at = (self.battle.as_ref())
            .filter(|b| draws_off(s) && b.quiet_since.is_none())
            .map(|b| b.at)
            .filter(|&at| away(at) && most_are_at(out(), at));
        let Some(at) = at else {
            self.withdrawal.at_ease();
            return false;
        };
        let there = |r: &&Seen| !r.broken() && r.pos.distance(at) <= BATTLE_REACH;
        let seen = enemy_buildings(s);
        let ours = (army.iter().copied())
            .chain(s.view.regiments.iter().filter(|r| ally_fighter(s, r)))
            .filter(there);
        let theirs = (s.view.regiments.iter())
            .filter(|r| is_foe(s, r) && fights(s, r))
            .filter(there);
        self.withdrawal.lost(s, ours, theirs, at, &seen)
    }

    /// Whether the Heart has become a stalemate to leave for a raid (see
    /// [`Marshal::decide`]): it has gone for the Heart a long while without
    /// holding it, or been beaten back from it `beaten_enough` times, and has
    /// regrouped since it last fell back. Never while it defends its
    /// buildings: the defence keeps the army home, so the raid would not
    /// happen, yet its window would start running out and the stalemate
    /// would be forgotten. It is weighed again once the defence is over. Nor
    /// while it does what an ally asked for.
    fn heart_stalemate(&self, now: u32, beaten_enough: impl FnOnce() -> u8) -> bool {
        !matches!(self.goal, Goal::Defend(_) | Goal::Withdraw(_))
            && !self.calls.in_hand(now)
            && now >= self.regroup_until
            && (self
                .contesting_since
                .is_some_and(|t| now >= t + HEART_PATIENCE)
                || self.heart_beaten > 0 && self.heart_beaten >= beaten_enough())
    }

    /// The regiments at home (not out) short of soldiers that go to stand
    /// by a reinforcement point until they are full again: from below
    /// [`MEND_BELOW`] of their strength, so one soldier short isn't worth
    /// the walk. A threat at home sends them out with the rest.
    fn pick_mending(&mut self, s: &Sense, army: &[&Seen]) {
        let was = core::mem::take(&mut self.mending);
        // With nowhere to refill, or no time to (see `last_stand`), they
        // stay with the army.
        if last_stand(s).is_some() {
            return;
        }
        if (self.rally).is_none_or(|at| s.world.reinforce_spot(s.party, to_fx_vec(at)).is_none()) {
            return;
        }
        // A badly cut-up regiment out on an attack, out of the fight and
        // steady (rallied, say), leaves it to refill: it would only be lost.
        // Its men no longer count for the attack, gone or set out with.
        if !matches!(self.goal, Goal::Defend(_) | Goal::Withdraw(_)) {
            for r in army {
                let spent = r.strength() < MEND_OUT_BELOW
                    && !r.engaged
                    && r.morale == MoraleState::Steady
                    && self.out.contains(&r.handle)
                    && s.world.can_reinforce(r.handle)
                    && s.world.refill_spot(r.handle).is_some();
                if spent {
                    self.out.retain(|h| *h != r.handle);
                    self.set_out_with = self.set_out_with.saturating_sub(u32::from(r.full));
                }
            }
        }
        self.mending.extend(
            army.iter()
                .filter(|r| !self.out.contains(&r.handle) && !self.guard.contains(&r.handle))
                .filter(|r| was.contains(&r.handle) || r.strength() < MEND_BELOW)
                // (Not out of a hole in the wall it holds.)
                .filter(|r| !self.wallwatch.holds(r.handle))
                // Somewhere this one can refill: the undead only by a
                // finished Reliquary.
                .filter(|r| s.world.can_reinforce(r.handle))
                .filter(|r| s.world.refill_spot(r.handle).is_some())
                .map(|r| r.handle),
        );
    }

    /// Each regiment refilling that isn't in reach of a reinforcement
    /// point yet marches to the nearest one. Those bound for the same one go
    /// on one order, as a player boxes the cut-up ones and sends them back
    /// together, and it doesn't wait on the attention routine orders leave
    /// in hand. (An order apiece, and routine, they never got one while a
    /// battle went on: twenty beaten regiments stood where they had stopped
    /// running for the rest of a Siege, holding a third of its supply.)
    fn send_to_reinforce(&mut self, s: &Sense, army: &[&Seen]) {
        let mut points: Vec<Vec2> = Vec::new();
        for r in army.iter().filter(|r| self.mending.contains(&r.handle)) {
            // The undead refill by a Reliquary (see `gc_sim::tithe`).
            if s.world.refills_here(r.handle) {
                continue;
            }
            let Some(spot) = s.world.refill_spot(r.handle) else {
                continue;
            };
            let to = s.terrain.clamp(v2(spot), 2.0);
            let point =
                (points.iter().position(|p| p.distance(to) <= SAME_POINT)).unwrap_or_else(|| {
                    points.push(to);
                    points.len() - 1
                });
            self.wants.push(Want {
                regiment: r.handle,
                act: Act::Move {
                    to,
                    facing: None,
                    pace: s.view.pace(r),
                    hunt: false,
                },
                priority: PRESSING,
                group: REFILLING + point as u32,
            });
        }
    }

    /// The enemy buildings it has seen standing, but those it gave up on
    /// for now (see [`STUCK_TICKS`]).
    fn open_buildings(&self, s: &Sense) -> Vec<Sighted> {
        let mut all = enemy_buildings(s);
        all.retain(|b| {
            !(self.given_up.iter())
                .any(|&(at, until)| s.now < until && at.distance(b.at) <= GIVEN_UP_REACH)
        });
        all
    }

    /// Where to attack: the enemy building it knows of nearest `from`,
    /// else the nearest enemy start it hasn't looked at.
    fn target(&mut self, s: &Sense, from: Vec2) -> Option<Vec2> {
        if let Some(at) = nearest(focused(s, self.open_buildings(s)), from) {
            return Some(at);
        }
        let home = s.view.regiments.iter().filter(|r| r.owner == s.party);
        // Look at starts as regiments pass them.
        for (i, &st) in s.kit.starts.iter().enumerate() {
            if !self.scouted.contains(&i) && home.clone().any(|r| r.pos.distance(st) <= SCOUTED) {
                self.scouted.push(i);
            }
        }
        // Its own and its friends' starts have their buildings on them.
        let friendly: Vec<Vec2> = s.world.structures().map_or(Vec::new(), |st| {
            st.iter()
                .filter(|v| !s.view.rival(s.party, v.owner))
                .map(|v| v2(v.centre()))
                .collect()
        });
        s.kit
            .starts
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.scouted.contains(i))
            .map(|(_, &p)| p)
            .filter(|p| friendly.iter().all(|f| f.distance(*p) > SCOUTED * 2.0))
            .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
    }

    /// Where to attack with a wave that is ready, if anywhere, `waited`
    /// minutes after it was due, and the journal line saying why.
    /// A level that weighs the odds goes for the enemy it has the best odds
    /// against, and sets out only when the odds are good enough for its
    /// caution (or its supply is full, and waiting gains nothing). It
    /// never goes before its wave is full, however good they look: it knows
    /// only the enemies it has seen, and went at a whole army with four
    /// regiments. The others go at the nearest enemy building.
    fn attack_plan(
        &mut self,
        s: &Sense,
        persona: &Personality,
        army: &[&Seen],
        waited: f32,
    ) -> Option<(Vec2, String)> {
        let from = centroid(army);
        let full = capped(s);
        if let Some(at) = dam_to_break(s, from) {
            let note = "Breaking their dam: its flood runs onto their town".to_string();
            return Some((at, note));
        }
        let odds = if s.plan.weighs_odds {
            self.best_odds(s, army, from)
        } else {
            None
        };
        let pushing = s.push_phase() == PushPhase::Due;
        let what = if pushing { "Timing push" } else { "Attacking" };
        // Into heavy Gut Fog only an ambusher goes, a timing push, or an
        // army at its fullest: the rest wait for it to drift off.
        let fog = s.world.gut_fog();
        let shy = s.world.fog()
            && fog.banks().len() >= usize::from(gc_sim::gut_fog::HEAVY_BANKS)
            && persona.doctrines.ambush < FOG_AMBUSHER
            && !pushing
            && !full;
        let clear = |t: &Vec2| !shy || !fog.covers(crate::perception::to_fx_vec(*t));
        let Some((t, margin)) = odds else {
            // It doesn't weigh odds, or knows nothing of theirs to weigh:
            // the nearest building it knows of, or look for them.
            return (self.target(s, from))
                .filter(clear)
                .map(|t| (t, format!("{what} with {} regiments", army.len())));
        };
        if !clear(&t) {
            return None;
        }
        // The longer an attack is due, the worse the odds it takes, down to
        // the worst its level does: an army that waits at home for ever is
        // no opponent at any level.
        let needed = (ODDS_NEEDED + ODDS_CAUTION * persona.caution() - ODDS_PER_MINUTE * waited)
            .max(s.plan.pace.worst_odds);
        // A push goes unless the odds are hopeless.
        let go = margin >= needed || full || pushing && margin >= PUSH_ODDS;
        go.then(|| {
            (
                t,
                format!("{what} with {} regiments: odds {margin:+.2}", army.len()),
            )
        })
    }

    /// The enemy building to attack with the best odds: for each enemy it
    /// knows a building of, the nearest such building, scored by how a
    /// fight against that enemy's whole army would go, less a little for
    /// distance.
    fn best_odds(&mut self, s: &Sense, army: &[&Seen], from: Vec2) -> Option<(Vec2, f32)> {
        let mut nearest: Vec<(u8, Vec2)> = Vec::new();
        let seen = self.open_buildings(s);
        // Only enemies whose army it has seen: odds against an army it
        // knows nothing of would be a guess.
        for b in &seen {
            if spymaster::army_of(s, b.owner).next().is_none() {
                continue;
            }
            match nearest.iter_mut().find(|(o, _)| *o == b.owner) {
                Some((_, at)) if at.distance(from) > b.at.distance(from) => *at = b.at,
                Some(_) => {}
                None => nearest.push((b.owner, b.at)),
            }
        }
        let weighed: Vec<(u8, Vec2, f32)> = nearest
            .into_iter()
            .map(|(o, at)| {
                let theirs = spymaster::likely_army(s, o);
                let margin = spymaster::odds_at(s, army.iter().copied(), theirs, at, &seen);
                (o, at, margin)
            })
            .collect();
        // Keep the odds for the lens.
        for &(o, _, margin) in &weighed {
            match self.odds.iter_mut().find(|(owner, ..)| *owner == o) {
                Some(kept) => *kept = (o, margin, s.now),
                None => self.odds.push((o, margin, s.now)),
            }
        }
        // The enemy its Sovereign goes for first scores higher: the others
        // must be much weaker to be worth turning aside for.
        weighed
            .into_iter()
            .map(|(o, at, margin)| {
                let focus = if s.focus == Some(o) { FOCUS_BONUS } else { 0.0 };
                (
                    at,
                    margin,
                    margin + focus - at.distance(from) / ODDS_PER_DISTANCE,
                )
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(at, margin, _)| (at, margin))
    }

    /// The supply it waits for before setting out: the usual wave, or its
    /// opening's smaller first wave until it has attacked once.
    fn wave_size(&self, s: &Sense, persona: &Personality) -> f32 {
        let usual = usual_wave(s, persona);
        match s.plan.early.first_wave.filter(|_| !self.attacked) {
            Some(w) => usual.min(f32::from(w)),
            None => usual,
        }
    }

    /// What the army is waiting for or doing beyond what its goal says, in
    /// a few words, for the AI lens; `push` is its Sovereign's timing push.
    pub fn plan_note(&self, now: u32, push: Option<u32>) -> Option<String> {
        let wave = self.wave;
        match self.goal {
            Goal::Gather if sovereign::push_phase(push, now) == PushPhase::Arming => {
                push.map(|t| {
                    format!(
                        "holding back to arm for its timing push at {}",
                        crate::lens::clock(t)
                    )
                })
            }
            Goal::Gather if now < self.regroup_until => Some(format!(
                "regrouping after a costly attack, {}s more",
                (self.regroup_until - now).div_ceil(TICKS_PER_SECOND)
            )),
            Goal::Gather => wave.map(|(have, want, ready)| {
                if ready && have < want {
                    format!("supply is full at {have}: waiting for a target or better odds")
                } else if ready {
                    format!("wave of {want} supply is ready: waiting for a target or better odds")
                } else {
                    format!("gathering until its wave is ready: {have} of {want} supply")
                }
            }),
            Goal::Attack(_) if now < self.raid_until => {
                Some("raiding enemy main buildings, leaving the Heart alone".to_string())
            }
            Goal::Heart(_) => self.contesting_since.map(|t| {
                format!(
                    "has fought for the Heart for {} min",
                    (now - t) / (60 * TICKS_PER_SECOND)
                )
            }),
            _ => None,
        }
    }

    /// Where a moat with no way over it lies before `at`, a regiment fills a
    /// place in and the rest wait (see [`moats`]): whether it does.
    fn fills_moat(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> bool {
        let way = self.moats.steer(s, going, at, &mut self.wants);
        let Way::Filling { crew, hold, ahead } = way else {
            return false;
        };
        let rest: Vec<&Seen> = (going.iter().copied())
            .filter(|r| r.handle != crew)
            .collect();
        march_at(s, &rest, hold, ahead, &mut self.wants, 3, true, PRESSING);
        true
    }

    /// At the target: every regiment goes for one of the nearest enemy
    /// buildings, towers first, spread over the few nearest.
    /// On a raid, main buildings next.
    fn knock_down(&mut self, s: &Sense, going: &[&Seen], at: Vec2, raiding: bool) {
        if self.fills_moat(s, going, at) {
            return;
        }
        // (A besieger's are off about their own work: see `siege_works`.)
        let striking: Vec<StructureHandle> = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party && siege_engine(s, r))
            .filter_map(|r| s.world.siege_target(r.handle))
            .collect();
        let engines = going.iter().any(|r| march_load(s, r) == Load::Engine);
        let rest = self.siege_works(s, going, at);
        let going = &rest[..];
        let mut targets = spymaster::enemy_sighted(s);
        // Come to break a dam: its tiles over the river and nothing else.
        let water = |t: &Sighted| t.role == Role::Dam && s.terrain.water(t.at);
        let breaking = targets.iter().any(|t| water(t) && t.at.distance(at) <= 1.5);
        // Walls and barricades in the way are knocked down too; a bridge is
        // anyone's to cross, stakes are walked through, a dam is broken only
        // on purpose, and an earth bank or a channel keeps nobody it
        // matters to knock down out (a moat is filled in, see `super::moats`).
        targets.retain(|t| {
            t.at.distance(at) <= AT_TARGET * 2.0
                && if breaking {
                    water(t)
                } else {
                    !matches!(
                        t.role,
                        Role::Bridge | Role::Stakes | Role::Dam | Role::Bank | Role::Channel
                    )
                }
        });
        if targets.is_empty() {
            return;
        }
        // Behind a moat, only the gate: its causeway leads there.
        let moat = match s.river >= crate::river::RiverUse::Times {
            true => moats::full_moats(s, false),
            false => Default::default(),
        };
        let mid = centroid(going);
        let near_side = |p: Vec2, gate: bool| gate || moats::first_on_way(&moat, mid, p).is_none();
        let by_causeway = !moat.is_empty() && targets.iter().any(|t| t.gate);
        if by_causeway {
            targets.retain(|t| near_side(t.at, t.gate));
        }
        // Towers first, then a gate by the target (it opens the way in),
        // then the buildings themselves; wall and barricade tiles only
        // when nothing else stands near.
        targets.sort_by(|a, b| {
            let key = |t: &Sighted| {
                let d = t.at.distance(at);
                (
                    t.role != Role::Defence,
                    !(t.gate && d <= AT_TARGET),
                    matches!(t.role, Role::Wall | Role::Barricade),
                    raiding && t.role != Role::Main,
                    d as i32,
                )
            };
            key(a).cmp(&key(b))
        });
        let mut storm = match breaking {
            true => None,
            false => Storm::at(s, at, AT_TARGET * 2.0),
        };
        if let Some(storm) = &mut storm {
            storm.engines = match s.besieging() {
                true => storm.walls.iter().any(|p| striking.contains(&p.handle)),
                false => engines,
            };
            if by_causeway {
                storm.walls.retain(|p| near_side(p.at, p.gate));
            }
        }
        if storm.is_none() {
            targets.truncate(3);
        }
        // No climbers among fewer than CLIMBERS_SHARE regiments. (Where a
        // gate can be opened from above, they go up by it instead.)
        let by_gate = storm.as_ref().is_some_and(Storm::shut);
        let held = if going.len() >= CLIMBERS_SHARE && !by_gate {
            enemy_walls_held(s)
        } else {
            Vec::new()
        };
        let mut climbers = 0;
        for (k, r) in going.iter().enumerate() {
            if r.engaged {
                continue;
            }
            // Foot near an enemy holding a raised wall go up it on ladders,
            // a share of them at most; they keep at it while they may.
            if climbers < going.len() / CLIMBERS_SHARE
                && self.may_go_up(s, r.handle)
                && let Some(&(_, tile)) = held
                    .iter()
                    .filter(|(p, _)| p.distance(r.pos) <= CLIMB_REACH)
                    .min_by(|a, b| a.0.distance(r.pos).total_cmp(&b.0.distance(r.pos)))
                && s.world.climb_check(r.handle, tile).is_ok()
            {
                climbers += 1;
                self.send_up(s, r.handle, tile);
                continue;
            }
            if let Some(storm) = &storm {
                self.storm(s, storm, (k, r), &targets, (&mut climbers, going.len()));
                continue;
            }
            // Keep at one it has already been sent to while it stands; one
            // that has stopped may be sent again.
            let current = s.world.siege_target(r.handle);
            if current.is_none() {
                self.orders.forget_landed(r.handle, s.now);
            }
            let t = match current.filter(|h| targets.iter().any(|t| t.handle == *h)) {
                Some(h) => h,
                None => targets[k % targets.len()].handle,
            };
            self.wants.push(Want {
                regiment: r.handle,
                act: Act::Siege(t),
                priority: 2,
                group: 0,
            });
        }
    }

    /// Who `army` sends up its walls against enemies at `threat`, for tests.
    #[cfg(test)]
    fn ranks(&mut self, s: &Sense, army: &[&Seen], threat: Vec2) -> Vec<(RegimentHandle, Vec2)> {
        self.find_wall_men(s, army, threat);
        let at = |t| v2(s.world.structures().unwrap().get(t).unwrap().centre());
        (self.manning.iter().map(|m| (m.0, at(m.1)))).collect()
    }

    /// What an attack at `at` would have `going` do, for tests.
    #[cfg(test)]
    pub(super) fn knocks_down(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> Vec<Want> {
        self.knock_down(s, going, at, false);
        std::mem::take(&mut self.wants)
    }

    /// One regiment's part in an attack on a walled town (see [`storm`]):
    /// up the wall by its gate, if there is room among the climbers, else
    /// at what it can get to.
    fn storm(
        &mut self,
        s: &Sense,
        storm: &Storm,
        (k, r): (usize, &Seen),
        targets: &[Sighted],
        (climbers, of): (&mut usize, usize),
    ) {
        let Some(want) = storm.order(s, (k, r), targets) else {
            return;
        };
        // (Up already on its way: it keeps to it while it may.)
        let at_wall = match want.act {
            Act::Siege(t) => storm.walls.iter().any(|p| p.handle == t),
            _ => false,
        };
        if at_wall
            && *climbers + storm.up < ((of + storm.up) / CLIMBERS_SHARE).min(CLIMBERS_MOST)
            && self.may_go_up(s, r.handle)
        {
            let on_way = match self.orders.last(r.handle) {
                Some(Act::Climb(t)) => s.world.climb_check(r.handle, t).is_ok().then_some(t),
                _ => None,
            };
            if let Some(tile) = on_way.or_else(|| storm.climb(s, r)) {
                *climbers += 1;
                self.send_up(s, r.handle, tile);
                return;
            }
        }
        if let Act::Siege(_) = want.act
            && s.world.siege_target(r.handle).is_none()
        {
            self.orders.forget_landed(r.handle, s.now);
        }
        self.wants.push(want);
    }

    /// Against enemies near home, send up to [`WALL_MEN`] archers (or foot
    /// where it has none) onto its raised walls nearest them, and keep
    /// them there while the enemies stay; when they go, the men come down
    /// with the rest of the army's orders.
    fn man_walls(&mut self, s: &Sense, army: &[&Seen], home: Option<Vec2>) {
        let threat = match (self.goal, home) {
            (Goal::Defend(at), Some(home)) if at.distance(home) <= MAN_HOME => Some(at),
            _ => None,
        };
        // (A Siege's defender has walls far from its hall, and mans them
        // before the storm is at them. A last stand needs everyone.)
        let near = match last_stand(s) {
            Some(_) => Vec::new(),
            None => besiegers(s),
        };
        self.besieged = !near.is_empty();
        // With none in sight it posts men all the same: the storm is sure
        // to come, and men sent once it shows arrive in the fight for the
        // wall and never get up.
        let post = match last_stand(s) {
            Some(_) => None,
            None => outer_walls(s),
        };
        self.posted = self.besieged || post.is_some();
        let threat = threat.or_else(|| near.first().copied()).or(post);
        let Some(threat) = threat else {
            self.manning.clear();
            return;
        };
        // Men whose tile has fallen, who broke, or who never got up are
        // let go (the last kept off walls till the fight ends).
        // (Round a whole fortress the way up is longer.)
        let grace = if self.posted { CLIMB_GRACE } else { WALL_GRACE };
        let late = s.now.saturating_sub(grace * gc_sim::TICKS_PER_SECOND);
        let structures = s.world.structures();
        // Those up where the attackers have gone from are free for the
        // stretch they went to.
        let idle = |at: Vec2| {
            !near.is_empty() && near.iter().all(|p| p.distance(at) > MAN_EARLY + STRETCH)
        };
        let mut dropped = Vec::new();
        self.manning.retain(|&(h, tile, since)| {
            let keep = army.iter().any(|r| r.handle == h && !r.broken())
                && (structures.and_then(|st| st.get(tile))).is_some_and(|v| !idle(v2(v.centre())))
                && (since > late || s.world.on_wall(h));
            if !keep && since <= late && !s.world.on_wall(h) {
                dropped.push(h);
            }
            keep
        });
        self.off_walls.extend(dropped);
        // (With some up already, the ranks are filled up now and then.)
        let looks = match walls::uses(s) && !self.manning.is_empty() {
            true => {
                self.manning.len() < RANKS_MOST && (s.now / THINK_TICKS).is_multiple_of(RANKS_EVERY)
            }
            false => self.manning.len() < WALL_MEN,
        };
        if looks {
            self.find_wall_men(s, army, threat);
        }
        let held = |h| self.wallwatch.holds(h);
        for &(regiment, tile, _) in self.manning.iter().filter(|m| !held(m.0)) {
            self.wants.push(Want {
                regiment,
                act: Act::Man(tile),
                priority: 3,
                group: 0,
            });
        }
    }

    /// Whether regiment `h` may be sent up a wall to climb: not one given
    /// up on, nor one sent up long ago that is still not there (that one
    /// is given up on now).
    fn may_go_up(&mut self, s: &Sense, h: RegimentHandle) -> bool {
        if self.off_walls.contains(&h) {
            return false;
        }
        // One that got up is timed afresh if sent again.
        self.climbing.retain(|c| !s.world.on_wall(c.0));
        let grace = if walls::uses(s) {
            CLIMB_GRACE
        } else {
            WALL_GRACE
        };
        let late = s.now.saturating_sub(grace * gc_sim::TICKS_PER_SECOND);
        let stuck = self
            .climbing
            .iter()
            .any(|&(c, since)| c == h && since <= late);
        if stuck {
            self.climbing.retain(|c| c.0 != h);
            self.off_walls.push(h);
        }
        !stuck
    }

    /// A Siege attacker's siege kit at work on the fortifications within
    /// [`WORKS_REACH`] of `at` (docs/48, "The siege kit"): each siege
    /// tower goes to dock at the raised wall tile nearest it (one its
    /// enemies man first) and keeps at it, and up to
    /// [`gc_sim::siege_kit::TOWER_REGIMENTS`] foot near a docked one go over it; each ram
    /// goes for the gate nearest it (else a wall, else a tower); each
    /// wall-breaker for the tower
    /// nearest it, else a wall (it stands off by itself). What of `going`
    /// is left for the rest of the army's orders: all of it outside a
    /// Siege, or for a defender.
    fn siege_works<'a>(&mut self, s: &Sense, going: &[&'a Seen], at: Vec2) -> Vec<&'a Seen> {
        if !s.besieging() || !going.iter().any(|r| siege_engine(s, r)) {
            return going.to_vec();
        }
        // The works by the ground the army fights for, else by the first
        // walled holding its side has still to take: slow engines set off
        // for the walls while the army fights for open ground.
        // A besieger knows the fortress it marches on, fog or no fog.
        // (Never its drawn works, bridges, dams or hidden traps.)
        let (fortified, buildings): (Vec<Sighted>, Vec<Sighted>) =
            (spymaster::enemy_structures(s, false).into_iter())
                .filter(|t| {
                    matches!(
                        t.role,
                        Role::Wall
                            | Role::Defence
                            | Role::Main
                            | Role::Outpost
                            | Role::Housing
                            | Role::Economy
                            | Role::Production
                            | Role::Tech
                            | Role::Heroes
                    )
                })
                .partition(|t| matches!(t.role, Role::Wall | Role::Defence));
        let mut ahead: Vec<_> = (s.world.holdings().iter())
            .filter(|h| !friendly(s, h.holder))
            .collect();
        ahead.sort_by_key(|h| (h.last, h.act));
        // The fortifications by the ground first; with none left by any
        // ground still to take, the defenders' other buildings there (their
        // halls and barracks: every main building down puts them out).
        let works = [&fortified, &buildings]
            .into_iter()
            .find_map(|of| {
                std::iter::once(at)
                    .chain(ahead.iter().map(|h| v2(h.at)))
                    .map(|p| -> Vec<&Sighted> {
                        (of.iter())
                            .filter(|t| t.at.distance(p) <= WORKS_REACH)
                            .collect()
                    })
                    .find(|w| !w.is_empty())
            })
            .unwrap_or_default();
        if works.is_empty() {
            return going.to_vec();
        }
        // A tower that got to its tile and has no dock there found the
        // ground before it fouled (a moat, stakes, rubble): it tries
        // another, not beside it.
        self.no_dock.retain(|t| s.now < t.1);
        for r in going.iter().filter(|r| siege_tower(s, r) && !r.engaged) {
            if walls::uses(s)
                && let Some(Act::Climb(t)) = self.orders.landed(r.handle, s.now)
                && s.world.dock_of(r.handle).is_none()
                && !self.no_dock.iter().any(|n| n.0 == t)
                && works
                    .iter()
                    .any(|w| w.handle == t && w.at.distance(r.pos) <= AT_DOCK)
            {
                self.no_dock.push((t, s.now + DOCK_AGAIN));
            }
        }
        let fouled: Vec<Vec2> = (works.iter())
            .filter(|w| self.no_dock.iter().any(|n| n.0 == w.handle))
            .map(|w| w.at)
            .collect();
        let manned = enemy_walls_held(s);
        let nearest = |from: Vec2, keep: &dyn Fn(&Sighted) -> bool| {
            (works.iter().copied())
                .filter(|t| keep(t))
                .min_by(|a, b| a.at.distance(from).total_cmp(&b.at.distance(from)))
        };
        let weakest_tower = || {
            (works.iter().copied())
                .filter(|t| t.role == Role::Defence)
                .min_by_key(|t| t.hp)
        };
        let mut rest = Vec::with_capacity(going.len());
        let mut docked = Vec::new();
        let escorts: Vec<Vec2> = (going.iter())
            .filter(|r| !siege_engine(s, r))
            .map(|r| r.pos)
            .collect();
        // A tower left standing that shoots at ground its side has taken,
        // or at a building or ramp it is putting up, kills what comes up
        // behind the army (workers above all): its breakers see to those
        // first, while the army is about.
        let kept: Vec<Vec2> = held_ground(s)
            .map(|h| v2(h.at))
            .chain(going_up(s))
            .collect();
        let harrying = || {
            (fortified.iter())
                .filter(|t| t.role == Role::Defence && kept.iter().any(|&p| t.reaches(p, 0.0)))
                .filter(|t| escorts.iter().any(|p| p.distance(t.at) <= WORKS_REACH))
                .min_by_key(|t| t.hp)
        };
        for &r in going {
            let engine = s.kit.unit(r.unit).and_then(|k| k.unit.engine);
            let target = match engine {
                None => {
                    rest.push(r);
                    continue;
                }
                Some(Engine::Tower) => match s.world.dock_of(r.handle) {
                    // Sent to a tile already: it keeps at it, wherever the
                    // army's fight has moved on to.
                    Some((tile, done)) => {
                        let at = works.iter().copied().find(|t| t.handle == tile);
                        if done {
                            docked.push((r.handle, tile, at.map_or(r.pos, |t| t.at)));
                        }
                        let Some(at) = at else {
                            continue;
                        };
                        Some(at)
                    }
                    // A raised wall tile: one seen that it may dock at,
                    // its enemies on it first; else an unseen wall to go
                    // and look at.
                    None => {
                        let may = |t: &Sighted| {
                            t.seen
                                && fouled.iter().all(|f| f.distance(t.at) > DOCK_APART)
                                && s.world.climb_check(r.handle, t.handle).is_ok()
                        };
                        let held = |t: &Sighted| manned.iter().any(|m| m.1 == t.handle) && may(t);
                        let unseen = |t: &Sighted| !t.seen && t.role == Role::Wall;
                        nearest(r.pos, &held)
                            .or_else(|| nearest(r.pos, &may))
                            .or_else(|| nearest(r.pos, &unseen))
                    }
                },
                // A ram goes for a gate, then (its roof shrugging off their
                // arrows) the towers, the weakest first with the
                // wall-breakers, then the walls.
                Some(Engine::Ram) => nearest(r.pos, &|t| t.gate)
                    .or_else(weakest_tower)
                    .or_else(|| nearest(r.pos, &|t| t.role == Role::Wall))
                    .or_else(|| nearest(r.pos, &|_| true)),
                // The wall-breakers shoot together at the weakest tower,
                // which falls before it is mended, then the next.
                Some(Engine::Breaker) => harrying()
                    .or_else(weakest_tower)
                    .or_else(|| nearest(r.pos, &|t| t.role == Role::Wall))
                    .or_else(|| nearest(r.pos, &|_| true)),
            };
            // It keeps behind its army's front on the way; one not seen yet
            // is gone up to till it is.
            // A wall-breaker shoots from within its range.
            let free = (s.world.units().get(usize::from(r.unit)))
                .map_or(0.0, |u| crate::perception::fx(u.range) - 2.0)
                .max(ESCORT_FREE);
            let behind = |t: &Sighted| {
                let gap = r.pos.distance(t.at);
                let front = (escorts.iter())
                    .map(|p| p.distance(t.at))
                    .min_by(f32::total_cmp)?;
                (gap > free && gap < front - ESCORT_LEAD)
                    .then(|| t.at + (r.pos - t.at).normalize_or_zero() * (front - ESCORT_LEAD))
            };
            let act = target.map(|t| match (engine, behind(t)) {
                (_, Some(to)) => Act::Move {
                    to: s.terrain.clamp(to, 2.0),
                    facing: None,
                    pace: 0.0,
                    hunt: false,
                },
                _ if !t.seen => Act::Move {
                    to: s
                        .terrain
                        .clamp(t.at + (r.pos - t.at).normalize_or_zero() * SIGHTING, 2.0),
                    facing: None,
                    pace: 0.0,
                    hunt: false,
                },
                (Some(Engine::Tower), _) => Act::Climb(t.handle),
                _ => Act::Siege(t.handle),
            });
            match act {
                Some(act) if !r.engaged => {
                    // One whose job has stopped (a dock dropped, a siege
                    // given up) may be sent again.
                    let stopped = match act {
                        Act::Climb(_) => s.world.dock_of(r.handle).is_none(),
                        Act::Siege(_) => s.world.siege_target(r.handle).is_none(),
                        _ => false,
                    };
                    if stopped {
                        self.orders.forget_landed(r.handle, s.now);
                    }
                    self.wants.push(Want {
                        regiment: r.handle,
                        act,
                        priority: 2,
                        group: match act {
                            Act::Siege(t) => siege_group(t),
                            _ => 0,
                        },
                    });
                }
                Some(_) => {}
                None => rest.push(r),
            }
        }
        // Foot over each docked tower while it has room, those already sent
        // to it first, then the nearest.
        for (tower, tile, by) in docked {
            let mut foot: Vec<&Seen> = (rest.iter().copied())
                .filter(|r| !r.engaged && r.pos.distance(by) <= FOLLOW_REACH)
                .filter(|r| s.world.climb_check(r.handle, tile).is_ok())
                .filter(|r| self.may_go_up(s, r.handle))
                .collect();
            let fresh = |r: &Seen| self.orders.last(r.handle) != Some(Act::Climb(tile));
            foot.sort_by(|a, b| {
                (fresh(a).cmp(&fresh(b)))
                    .then_with(|| a.pos.distance(by).total_cmp(&b.pos.distance(by)))
            });
            foot.truncate(usize::from(s.world.dock_room(tower)));
            for r in foot {
                self.send_up(s, r.handle, tile);
                rest.retain(|o| o.handle != r.handle);
            }
        }
        rest
    }

    /// Send regiment `h` up onto wall tile `tile`, noting when it set off.
    fn send_up(&mut self, s: &Sense, h: RegimentHandle, tile: StructureHandle) {
        if !self.climbing.iter().any(|c| c.0 == h) {
            self.climbing.push((h, s.now));
        }
        self.wants.push(Want {
            regiment: h,
            act: Act::Climb(tile),
            priority: 2,
            group: 0,
        });
    }

    /// Whether regiment `h` is one it keeps on its walls, or behind a hole
    /// in them.
    fn mans(&self, h: RegimentHandle) -> bool {
        self.manning.iter().any(|m| m.0 == h) || self.wallwatch.holds(h)
    }

    /// Send more of `army` onto its raised walls nearest `threat`, up to
    /// [`WALL_MEN`].
    fn find_wall_men(&mut self, s: &Sense, army: &[&Seen], threat: Vec2) {
        if walls::uses(s) {
            self.find_ranks(s, army, threat);
            return;
        }
        let Some(st) = s.world.structures() else {
            return;
        };
        let table = st.buildings();
        let mut walls: Vec<(f32, StructureHandle)> = st
            .iter()
            .filter(|v| v.owner == s.party && v.finished())
            .filter(|v| {
                table
                    .get(usize::from(v.building))
                    .is_some_and(|b| b.role == Role::Wall)
            })
            .map(|v| (v2(v.centre()).distance(threat), v.handle))
            .filter(|&(d, _)| d <= MAN_REACH)
            .collect();
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Archers first, then foot; never one already in a fight.
        let mut men: Vec<&Seen> = army
            .iter()
            .copied()
            .filter(|r| !r.engaged && !self.mans(r.handle) && !self.off_walls.contains(&r.handle))
            .collect();
        men.sort_by_key(|r| s.view.unit(r).class != Class::Ranged);
        for r in men {
            if self.manning.len() >= WALL_MEN {
                break;
            }
            let free = walls
                .iter()
                .map(|w| w.1)
                .filter(|t| !self.manning.iter().any(|m| m.1 == *t))
                .find(|&t| s.world.man_check(r.handle, t).is_ok());
            if let Some(t) = free {
                self.manning.push((r.handle, t, s.now));
            }
        }
    }

    /// [`Marshal::find_wall_men`] for one who knows walls: the stretches by
    /// a gate first, none where the wall was lost a while ago, and on one
    /// wide enough for two ranks a regiment of foot before the archers.
    fn find_ranks(&mut self, s: &Sense, army: &[&Seen], threat: Vec2) {
        let own = walls::own(s);
        let reach = match s.defending() {
            true => MAN_EARLY,
            false => MAN_REACH,
        };
        let mut stretches: Vec<(f32, &walls::Piece)> = (own.iter())
            .filter(|p| p.walkway && p.at.distance(threat) <= reach)
            .filter(|p| !self.wallwatch.lost(p.at, s.now))
            .map(|p| {
                let by = |g: &walls::Piece| g.gate && walls::touch(g.foot, p.foot);
                let gate = if own.iter().any(by) { GATE_WORTH } else { 0.0 };
                (p.at.distance(threat) - gate, p)
            })
            .collect();
        stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
        let wide = stretches.iter().any(|p| p.1.wide);
        let most = match wide && walls::masters(s) {
            true => RANKS_MOST,
            false => WALL_MEN,
        };
        let shoots = |h| (s.view.get(h)).is_some_and(|r| s.view.unit(r).class == Class::Ranged);
        let mut men: Vec<&Seen> = (army.iter().copied())
            .filter(|r| !r.engaged && !self.mans(r.handle) && !self.off_walls.contains(&r.handle))
            .collect();
        if men.is_empty() || self.manning.len() >= most {
            return;
        }
        men.sort_by(|a, b| a.pos.distance(threat).total_cmp(&b.pos.distance(threat)));
        // Stretches a little way apart first, then whatever is left.
        for apart in [STRETCH, 0.5] {
            for (_, p) in &stretches {
                let clear = |m: &(RegimentHandle, StructureHandle, u32)| {
                    m.1 == p.handle
                        || (own.iter().find(|q| q.handle == m.1))
                            .is_none_or(|q| q.at.distance(p.at) >= apart)
                };
                if !self.manning.iter().all(clear) {
                    continue;
                }
                for ranged in [true, false] {
                    if self.manning.len() >= most {
                        return;
                    }
                    let here = || self.manning.iter().filter(|m| m.1 == p.handle);
                    let full = match p.wide {
                        true => here().any(|m| shoots(m.0) == ranged),
                        false => here().next().is_some(),
                    };
                    if full {
                        continue;
                    }
                    let fits = |r: &&Seen| {
                        shoots(r.handle) == ranged && s.world.man_check(r.handle, p.handle).is_ok()
                    };
                    if let Some(k) = men.iter().position(fits) {
                        let r = men.remove(k);
                        let since = s.now + walk_ticks(r.pos.distance(p.at));
                        self.manning.push((r.handle, p.handle, since));
                    }
                }
            }
        }
    }

    /// A Siege's defender sends riders out from its line at `line`
    /// against an enemy siege engine or worker nobody guards (see
    /// [`SALLY_RIDERS`]), and brings them back once it falls, is guarded,
    /// draws off or they have been out long enough. A line for the
    /// journal when it sends them.
    fn sally(&mut self, s: &Sense, army: &[&Seen], line: Vec2) -> Option<String> {
        if !s.defending() {
            self.sallies.clear();
            return None;
        }
        let rival = |r: &Seen| s.view.rival(s.party, r.owner) && !r.broken();
        let guards: Vec<Vec2> = (s.view.regiments.iter())
            .filter(|g| rival(g) && fights(s, g))
            .map(|g| g.pos)
            .collect();
        let prey = |r: &Seen| {
            rival(r)
                && r.pos.distance(line) <= SALLY_REACH
                && !fights(s, r)
                && guards.iter().all(|g| g.distance(r.pos) > SALLY_GUARD)
        };
        let out_of_time = self.sallies.iter().any(|x| s.now >= x.2 + SALLY_MOST);
        // Riders on the walls, refilling or out on an attack are not free.
        let busy: Vec<RegimentHandle> = (army.iter().map(|r| r.handle))
            .filter(|&h| self.mans(h) || self.mending.contains(&h) || self.out.contains(&h))
            .collect();
        let free = |h: RegimentHandle| !busy.contains(&h);
        let before = self.sallies.len();
        self.sallies.retain(|&(rider, target, since)| {
            s.now < since + SALLY_MOST
                && free(rider)
                && army.iter().any(|r| r.handle == rider && !r.broken())
                && s.view.get(target).is_some_and(|t| t.models > 0 && prey(t))
        });
        if out_of_time && before > 0 && self.sallies.is_empty() {
            self.sally_rest = s.now + SALLY_MOST;
        }
        let mut note = None;
        if self.sallies.is_empty()
            && s.now >= self.sally_rest
            && let Some(target) = (s.view.regiments.iter())
                .filter(|r| prey(r))
                .min_by(|a, b| a.pos.distance(line).total_cmp(&b.pos.distance(line)))
        {
            let mut riders: Vec<&Seen> = (army.iter().copied())
                .filter(|r| s.view.unit(r).class == Class::Shock && !r.engaged)
                .filter(|r| free(r.handle))
                .collect();
            riders.sort_by(|a, b| {
                (a.pos.distance(target.pos)).total_cmp(&b.pos.distance(target.pos))
            });
            for r in riders.iter().take(SALLY_RIDERS) {
                self.sallies.push((r.handle, target.handle, s.now));
            }
            let n = self.sallies.len();
            if n > 0 {
                let worker = unit_of(s, target).is_some_and(|u| u.worker);
                note = Some(format!(
                    "Sallying with {n} {} against an unguarded enemy {}",
                    if n == 1 { "rider" } else { "riders" },
                    if worker { "worker" } else { "siege engine" }
                ));
            }
        }
        for &(rider, target, _) in &self.sallies {
            self.wants.push(Want {
                regiment: rider,
                act: Act::Attack(target),
                priority: PRESSING,
                group: 0,
            });
        }
        note
    }

    /// Stand on the Heart: the few nearest it close round its middle, the
    /// rest in a ring further out facing away from it.
    fn hold_heart(&mut self, s: &Sense, going: &[&Seen], at: Vec2) {
        // A besieger whose ground is up on a height only ramps reach holds
        // a ramp site's foot first, so its workers can lay one there (see
        // `siegework`); its kit works the rim above meanwhile.
        if s.besieging()
            && let Some(foot) = self.ramp_foot(s, going, at)
        {
            let rest = self.siege_works(s, going, foot);
            self.standing_off = false;
            self.ring(s, &rest, foot);
            return;
        }
        if s.besieging() && self.fills_moat(s, going, at) {
            return;
        }
        let rest = self.siege_works(s, going, at);
        let going = &rest[..];
        // A besieger at walled ground stands off while its siege kit
        // works, then storms the works; once in, it holds the ground.
        if s.besieging() {
            match self.siege_approach(s, going, at) {
                Approach::StandOff(spot) => {
                    self.holders.clear();
                    let face = (at - spot).normalize_or(Vec2::Y);
                    march_at(s, going, spot, face, &mut self.wants, 2, false, PRESSING);
                    return;
                }
                // Storming, it marches in (through a gate or breach if one
                // is open); held up short of the ground, it knocks down
                // the towers, gates and walls in the way.
                Approach::Storm { covered } => {
                    // Those still far off come up as one body meanwhile.
                    let (near, far): (Vec<&Seen>, Vec<&Seen>) = (going.iter()).partition(|r| {
                        !walls::uses(s) || r.pos.distance(at) <= WORKS_REACH + STAND_BACK
                    });
                    if covered || self.storm_held_up(s, &near, at) {
                        let before = self.wants.len();
                        self.holders.clear();
                        self.knock_down(s, &near, at, false);
                        if self.wants.len() > before {
                            if !far.is_empty() {
                                self.ring(s, &far, at);
                            }
                            return;
                        }
                    }
                }
                Approach::Hold => {}
            }
        }
        self.ring(s, going, at);
    }

    /// Stand `going` round `at`: up to [`HEART_HOLDERS`] in a close ring
    /// on it, the rest in a screen about them. Those still far off march
    /// up as one body first: an order apiece for a whole army across the
    /// map ran its orders dry, and a third of it never set off.
    fn ring(&mut self, s: &Sense, going: &[&Seen], at: Vec2) {
        // The places are shared out over the whole army, so they hold
        // still as the body comes up.
        let n = going.len();
        let (mut near, mut fighters, mut engines) = (Vec::new(), Vec::new(), Vec::new());
        // Outside a Siege the Heart is held as it always was: each to its
        // place from wherever it is.
        let siege = s.besieging();
        for &r in going {
            if !siege || r.pos.distance(at) <= RING_NEAR {
                near.push(r);
            } else if siege_engine(s, r) {
                // Siege engines come on at their own pace, apart: in the
                // body they would hold it to theirs.
                engines.push(r);
            } else {
                fighters.push(r);
            }
        }
        for (body, brigade) in [(fighters, 2), (engines, 4)] {
            if !body.is_empty() {
                let face = (at - centroid(&body)).normalize_or(Vec2::Y);
                march_at(
                    s,
                    &body,
                    at,
                    face,
                    &mut self.wants,
                    brigade,
                    false,
                    PRESSING,
                );
            }
        }
        let going = &near[..];
        // Holders keep their places; the nearest others fill any gaps.
        self.holders
            .retain(|h| going.iter().any(|r| r.handle == *h));
        let mut rest: Vec<&Seen> = going
            .iter()
            .copied()
            .filter(|r| !self.holders.contains(&r.handle))
            .collect();
        rest.sort_by(|a, b| a.pos.distance(at).total_cmp(&b.pos.distance(at)));
        let gaps = HEART_HOLDERS.saturating_sub(self.holders.len());
        self.holders
            .extend(rest.iter().take(gaps).map(|r| r.handle));
        let order = self
            .holders
            .iter()
            .filter_map(|h| going.iter().find(|r| r.handle == *h))
            .chain(rest.iter().skip(gaps));
        for (k, r) in order.enumerate() {
            let (radius, i, of) = if k < HEART_HOLDERS {
                (HEART_RING, k, n.min(HEART_HOLDERS))
            } else {
                (HEART_SCREEN, k - HEART_HOLDERS, n - HEART_HOLDERS)
            };
            let angle = std::f32::consts::TAU * i as f32 / of.max(1) as f32;
            let out = Vec2::from_angle(angle);
            let spot = s.terrain.clamp(at + out * radius, 2.0);
            self.wants.push(Want {
                regiment: r.handle,
                act: Act::Move {
                    to: spot,
                    facing: Some(out),
                    pace: 0.0,
                    hunt: false,
                },
                priority: PRESSING,
                group: 0,
            });
        }
    }
}

impl Marshal {
    /// Where a besieger goes to hold a ramp site's foot (docs/48, "The
    /// siege kit"), if it must: its ground at `at` stands up on a height
    /// near the map's ramp sites, and no ramp of its side stands finished
    /// on any of them. The site it picked before while that one's foot is
    /// still the place; else the one whose foot the fewest enemy towers
    /// reach, the nearest the army among those. Not once some of the army
    /// is up on the ground (by a road, say), nor past [`INVEST_MOST`] at
    /// one foot: defenders on the rim can keep a ramp from ever going up.
    fn ramp_foot(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> Option<Vec2> {
        if going.iter().any(|r| r.pos.distance(at) <= HEART_SCREEN) {
            return None;
        }
        let sites = s.world.ramp_sites();
        let siege = s.world.siege_view()?;
        let structures = s.world.structures()?;
        let table = structures.buildings();
        let opened = |k: usize| {
            let tiles = s.world.ramp_site_tiles(k);
            let built = (structures.iter())
                .filter(|v| siege.attacks(v.owner) && v.finished())
                .filter(|v| table[usize::from(v.building)].is_ramp())
                .filter(|v| {
                    let c = v2(v.centre());
                    tiles.contains(&(c.x.floor() as i32, c.y.floor() as i32))
                })
                .count();
            !tiles.is_empty() && built >= tiles.len()
        };
        let up = |k: usize| {
            let site = &sites[k];
            let (foot, top) = (v2(site.foot_point()), v2(site.top_point()));
            let (low, high) = (s.terrain.height(foot), s.terrain.height(top));
            high > low
                && s.terrain.height(at) >= (low + high) / 2.0
                && top.distance(at) <= RAMP_GROUND
        };
        let near: Vec<usize> = (0..sites.len()).filter(|&k| up(k)).collect();
        if near.is_empty() || near.iter().any(|&k| opened(k)) {
            self.ramp_site = None;
            return None;
        }
        let towers = spymaster::enemy_structures(s, false);
        let covered = |p: Vec2| (towers.iter()).filter(|t| t.reaches(p, 0.0)).count();
        let mid = centroid(going);
        let (k, since) = self
            .ramp_site
            .filter(|(k, _)| near.contains(k))
            .or_else(|| {
                let k = near.iter().copied().min_by(|&a, &b| {
                    let (fa, fb) = (v2(sites[a].foot_point()), v2(sites[b].foot_point()));
                    (covered(fa).cmp(&covered(fb)))
                        .then_with(|| fa.distance(mid).total_cmp(&fb.distance(mid)))
                })?;
                Some((k, s.now))
            })?;
        self.ramp_site = Some((k, since));
        (s.now < since + INVEST_MOST).then(|| v2(sites[k].foot_point()))
    }

    /// Whether a besieger storming walled ground at `at` is held up short
    /// of it: it has come no nearer for [`STORM_HELD`] (a fight on
    /// the way isn't being held up).
    fn storm_held_up(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> bool {
        if going.is_empty() {
            return false;
        }
        // (By its nearest: more coming up behind move the middle back.)
        let d = match walls::uses(s) {
            true => (going.iter().map(|r| r.pos.distance(at))).fold(f32::MAX, f32::min),
            false => centroid(going).distance(at),
        };
        let fighting = self.battle.is_some();
        s.now >= no_nearer_since(&mut self.approach, at, d, fighting, s.now) + STORM_HELD
    }

    /// How a besieger's army goes at the ground at `at` (docs/48, stage
    /// 5). Ground with no enemy works near it, or that some of the army
    /// has got into, it holds. Walled ground it stands off from, out of
    /// its towers' reach, while its siege kit knocks the towers and walls
    /// about; it storms the works once the fight there looks good enough
    /// (the towers that still stand counted in), or its supply is full and
    /// the odds aren't hopeless, or it has stood off [`INVEST_MOST`].
    fn siege_approach(&mut self, s: &Sense, going: &[&Seen], at: Vec2) -> Approach {
        // What it waits on its kit for is the towers that reach the
        // ground: bare walls it marches up to and knocks down if they hold
        // it up (see `hold_heart`).
        let works: Vec<Sighted> = (spymaster::enemy_structures(s, false).into_iter())
            .filter(|t| t.reaches(at, STAND_CLEAR))
            .collect();
        // Its allies storm with it: once one of theirs is in, it goes in
        // too, and their fighters near count in the fight's odds.
        let allies: Vec<&Seen> = (s.view.regiments.iter())
            .filter(|r| ally_fighter(s, r) && r.pos.distance(at) <= ALLY_REACH)
            .collect();
        let inside = (going.iter().chain(&allies)).any(|r| r.pos.distance(at) <= HEART_SCREEN);
        if works.is_empty() || inside || going.is_empty() {
            self.standing_off = false;
            return Approach::Hold;
        }
        // Its patience is counted from when it first stood off from this
        // ground, through any fight or regrouping since.
        let since = match self.invest_clock {
            Some((g, since)) if g == at => since,
            _ => s.now,
        };
        self.invest_clock = Some((at, since));
        // A tower it has seen standing that reaches the ground itself: a
        // storm knocks it down before it stands on the ground under it.
        let storm = Approach::Storm {
            covered: works.iter().any(|t| t.seen && t.reaches(at, 0.0)),
        };
        // Standing off is waiting for its siege kit: with none on the way
        // it has nothing to wait for.
        let kit = (s.view.regiments.iter())
            .any(|r| r.owner == s.party && siege_engine(s, r) && r.pos.distance(at) <= KIT_REACH);
        let waited = !kit || s.now >= since + INVEST_MOST;
        let good_odds = || {
            let theirs: Vec<&Seen> = (s.view.regiments.iter())
                .filter(|r| is_foe(s, r) && !r.broken() && r.pos.distance(at) <= WORKS_REACH)
                .collect();
            let ours = going.iter().chain(&allies).copied();
            let odds = spymaster::odds_at(s, ours, theirs, at, &works);
            odds >= ODDS_NEEDED || capped(s) && odds >= PUSH_ODDS
        };
        let from = self.rally.unwrap_or_else(|| centroid(going));
        let Some(spot) = stand_off_spot(s, &works, at, from) else {
            self.standing_off = false;
            return storm;
        };
        // It storms together: once half of it is up by the works (a few at
        // a time, they die under the towers), and then for as long as any
        // of it is there.
        let up = (going.iter())
            .filter(|r| by_works(r, at) || r.pos.distance(spot) <= MUSTERED)
            .count();
        let together = !walls::uses(s)
            || self.mustered == Some(at) && up > 0
            || 2 * up >= going.len()
            || s.now >= since + 2 * INVEST_MOST;
        if together && (waited || good_odds()) {
            self.standing_off = false;
            self.mustered = Some(at);
            return storm;
        }
        self.mustered = None;
        self.standing_off = true;
        Approach::StandOff(spot)
    }
}

/// How a besieger's army goes at the ground it fights for (see
/// [`Marshal::siege_approach`]).
enum Approach {
    Hold,
    StandOff(Vec2),
    /// `covered`: a tower stands that reaches the ground itself.
    Storm {
        covered: bool,
    },
}

/// The longest a besieger stands off from walled ground before it storms
/// the works anyway: the clock runs for the defenders.
const INVEST_MOST: u32 = 150 * TICKS_PER_SECOND;
/// How near the place it stands off at a regiment counts as come up to
/// storm with the rest, in tiles.
const MUSTERED: f32 = 24.0;
/// How far beyond the works those of a storm still stand, some waiting
/// clear of a gap, in tiles.
const STAND_BACK: f32 = 10.0;
/// How near walled ground its siege kit must be for a besieger to stand
/// off and wait for it, in tiles.
const KIT_REACH: f32 = 120.0;
/// How long a storm's middle comes no nearer the ground before it knocks
/// down the works in its way.
const STORM_HELD: u32 = 20 * TICKS_PER_SECOND;
/// How near the top of a ramp site a besieger's ground must be for it to
/// hold the site's foot for a ramp, in tiles.
const RAMP_GROUND: f32 = 70.0;
/// How far beyond a tower's reach it stands off, in tiles.
const STAND_CLEAR: f32 = 6.0;
/// The nearest it stands off to the ground, in tiles: beyond where the
/// defenders standing on it would come out to fight ([`ENGAGE`]).
const STAND_NEAREST: f32 = ENGAGE + 4.0;

/// Whether `r` is by the works of the ground at `at`.
fn by_works(r: &Seen, at: Vec2) -> bool {
    r.pos.distance(at) <= WORKS_REACH
}

/// Where a besieger stands off from walled ground at `at` (see
/// [`Marshal::siege_approach`]): the nearest walkable spot on the way back
/// towards `from` that is out of every tower's reach among `works` and at
/// least [`STAND_NEAREST`] from the ground.
fn stand_off_spot(s: &Sense, works: &[Sighted], at: Vec2, from: Vec2) -> Option<Vec2> {
    let back = (from - at).normalize_or_zero();
    if back == Vec2::ZERO {
        return None;
    }
    let length = from.distance(at).max(STAND_NEAREST + 40.0);
    let clear = |p: Vec2| works.iter().all(|t| !t.reaches(p, STAND_CLEAR));
    let mut d = STAND_NEAREST;
    while d <= length {
        let p = at + back * d;
        if clear(p) && s.terrain.walkable(p) {
            return Some(s.terrain.clamp(p, 2.0));
        }
        d += 2.0;
    }
    None
}

/// Whether it takes an army home from a fight it is losing. A besieger
/// never does: its war chest makes up what it loses, the clock runs against
/// it, and its slow engines would turn for home with the army. (An attack
/// that has cost it too much gathers again at its front.)
fn draws_off(s: &Sense) -> bool {
    s.plan.draws_off && !s.besieging()
}

/// The supply a besieger storms its next ground with, `waited` minutes
/// after it might have gone (see [`Marshal::decide`]): its level's share
/// of [`STORM_SHARE`].
fn besieging_wave(s: &Sense, waited: f32) -> f32 {
    let gathers = waited < STORM_PATIENCE && siege_ground(s).is_some_and(|h| h.holder.is_some());
    let Some(bank) = s.world.bank(s.party).filter(|_| gathers) else {
        return FIRST_WAVE;
    };
    (STORM_SHARE * s.plan.pace.wave * bank.supply_cap as f32).max(FIRST_WAVE)
}

/// The ground its side holds in a Siege.
fn held_ground<'a>(s: &'a Sense) -> impl Iterator<Item = &'a gc_sim::siege::Holding> + Clone {
    (s.world.holdings().iter()).filter(|h| h.kind.is_ground() && friendly(s, h.holder))
}

/// The supply in fighters it waits for before setting out: a wave that
/// grows with the game and shrinks with aggression.
fn usual_wave(s: &Sense, persona: &Personality) -> f32 {
    let minutes = s.now as f32 / (60.0 * TICKS_PER_SECOND as f32);
    let boldness = 1.1 - 0.2 * persona.aggression();
    ((FIRST_WAVE + PER_MINUTE * minutes) * boldness * s.plan.pace.wave).min(BIGGEST_WAVE)
}

/// Whether its supply is used up to within a regiment or so of the most it
/// can ever have: waiting for a bigger army gains nothing. (Short of
/// housing is not that: every level marched on hopeless odds, with
/// whatever it had, each time it came near the supply its houses held.)
fn capped(s: &Sense) -> bool {
    s.world
        .bank(s.party)
        .is_some_and(|b| b.supply_used + CAP_SLACK >= supply_ceiling(s, b).max(1))
}

/// Whether its supply (workers too) is four fifths of the limit or more:
/// its army is near as big as it gets, and out on an attack it goes to
/// hold the Heart, which wins,
/// rather than hunt about the map for bases. Full armies marching from one
/// far start to another left games of four undecided.
fn near_limit(s: &Sense) -> bool {
    (s.world.bank(s.party)).is_some_and(|b| b.supply_used >= supply_ceiling(s, b) * 4 / 5)
}

/// The most supply it can ever field: [`SUPPLY_LIMIT`], or in a Siege its
/// own cap, which its holdings raise past that.
pub(super) fn supply_ceiling(s: &Sense, b: gc_sim::economy::Bank) -> u32 {
    if s.world.siege_view().is_some() {
        b.supply_cap
    } else {
        SUPPLY_LIMIT
    }
}

/// How far from its army a mind goes to break an enemy dam, tiles.
const DAM_ATTACK_REACH: f32 = 70.0;

/// For a General or Warlord, a seen enemy dam within [`DAM_ATTACK_REACH`]
/// of `from`, a third full or more, whose flood would come down on seen
/// enemy buildings on the floodplain below and on none of its own: the
/// seen tile of it over the river nearest `from`.
fn dam_to_break(s: &Sense, from: Vec2) -> Option<Vec2> {
    let rivers = s.world.flood().rivers();
    if s.river < crate::river::RiverUse::Uses || rivers.dams().is_empty() {
        return None;
    }
    let full: Vec<_> = (rivers.dams().iter().enumerate())
        .filter(|&(k, d)| {
            // Whoever works it (in a Siege, a dam's holding's holder).
            s.world
                .dam_worker(k)
                .is_some_and(|p| s.view.rival(s.party, p))
                && d.holding()
                && rivers.dam_level(k) >= gc_sim::rivers::dams::DAM_CREST / 3
        })
        .map(|(_, d)| d)
        .collect();
    if full.is_empty() {
        return None;
    }
    let seen = spymaster::enemy_sighted(s);
    let st = s.world.structures()?;
    let tile = |p: Vec2| (p.x.floor() as i32, p.y.floor() as i32);
    let on_plain = |below: &[usize], (x, y): (i32, i32)| {
        rivers.on_floodplain(x, y) && (rivers.stretch_at(x, y)).is_some_and(|t| below.contains(&t))
    };
    let far = |p: &Vec2| p.distance(from);
    (full.into_iter())
        .filter_map(|d| {
            let near = (seen.iter())
                .filter(|b| d.tiles().contains(&b.handle) && s.terrain.water(b.at))
                .map(|b| b.at)
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .filter(|p| far(p) <= DAM_ATTACK_REACH)?;
            let below = crate::river::below_dam(rivers, d.stretch());
            let theirs =
                (seen.iter()).any(|b| !spymaster::is_works(b.role) && on_plain(&below, tile(b.at)));
            let ours = st
                .iter()
                .any(|v| v.owner == s.party && on_plain(&below, v.tile));
            (theirs && !ours).then_some(near)
        })
        .min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// Where to raid: the nearest enemy main building it has seen, as
/// breaking those is what wins.
fn raid_target(buildings: Vec<Sighted>, s: &Sense, from: Vec2) -> Option<Vec2> {
    let mains = buildings.into_iter().filter(|b| b.role == Role::Main);
    nearest(focused(s, mains.collect()), from)
}

/// The buildings of the enemy its Sovereign goes for first, if it has
/// seen any; else all of them.
fn focused(s: &Sense, mut buildings: Vec<Sighted>) -> Vec<Sighted> {
    if let Some(f) = s.focus
        && buildings.iter().any(|b| b.owner == f)
    {
        buildings.retain(|b| b.owner == f);
    }
    buildings
}

/// Where the building nearest `from` stands.
fn nearest(buildings: Vec<Sighted>, from: Vec2) -> Option<Vec2> {
    buildings
        .into_iter()
        .map(|b| b.at)
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
}

/// Where the enemies at its buildings (`threat`, from [`threat_to_home`])
/// keep an army home to defend, if they do: one going for the Heart
/// (`on_heart`) or not, its wave `ready` or not, the Heart standing as
/// `heart` gives it (see [`defends`]).
fn keeps_home(
    threat: Option<(Vec2, bool)>,
    on_heart: bool,
    ready: bool,
    heart: impl FnOnce() -> HeartNow,
) -> Option<Vec2> {
    let (at, at_home) = threat?;
    defends(at_home, on_heart, ready, heart).then_some(at)
}

/// How the Titan's Heart stands, as an army weighs going for it (see
/// [`HeartNow::see`]).
#[derive(Clone, Copy, Debug)]
struct HeartNow {
    /// Where it is, if it is open, not held by its own side, and worth
    /// going for.
    to_take: Option<Vec2>,
    /// An enemy holds it, and that is worth stopping.
    enemy_holds: bool,
    we_hold: bool,
}

impl HeartNow {
    /// The Heart as `s` shows it, `raiding` or not. A raid leaves the
    /// Heart be (as if it were shut and nobody held it) unless a lone
    /// enemy has held it a while (see [`lone_alarm`]): nobody else will
    /// stop them, and they win.
    fn see(s: &Sense, raiding: bool) -> HeartNow {
        let holder = heart_holder(s);
        let enemy = holder.map(|(enemy, _)| enemy);
        let open = ground(s).filter(|h| h.open).map(|h| v2(h.at));
        HeartNow::gated(open, enemy, raiding, || lone_alarm(s, holder))
    }

    /// The Heart at `open` (if it is open) and held by an enemy
    /// (`Some(true)`), by its own side (`Some(false)`) or nobody, with the
    /// raid's gating: `lone` is asked only for a raid that would mind it.
    fn gated(
        open: Option<Vec2>,
        enemy: Option<bool>,
        raiding: bool,
        lone: impl FnOnce() -> bool,
    ) -> HeartNow {
        let open = open.filter(|_| enemy != Some(false));
        let enemy_holds = enemy == Some(true);
        let minded = (open.is_some() || enemy_holds) && (!raiding || lone());
        HeartNow {
            to_take: open.filter(|_| minded),
            enemy_holds: enemy_holds && minded,
            we_hold: enemy == Some(false),
        }
    }
}

/// Whether enemies at its buildings (`at_home`, or at an outlying one)
/// keep an army home, one going for the Heart (`on_heart`) or not. Home
/// first, but a threat to outlying buildings doesn't pull the army off the
/// Titan's Heart: a game of armies guarding sprawling bases never ends
/// otherwise. `heart` is asked for only for a threat away from home.
fn defends(at_home: bool, on_heart: bool, ready: bool, heart: impl FnOnce() -> HeartNow) -> bool {
    if at_home {
        return true;
    }
    let heart = heart();
    heart.to_take.is_none() && !heart.we_hold || !(on_heart || heart.enemy_holds || ready)
}

/// Whether the attackers of its own side's ground `h` are taking it back.
fn rival_taking(s: &Sense, h: &gc_sim::siege::Holding) -> bool {
    friendly(s, h.holder)
        && h.kind.is_ground()
        && h.taking.is_some_and(|(p, _)| !friendly(s, Some(p)))
}

/// What the army's journal calls the ground it fights for (see
/// [`ground`]): `heart` (the Titan's Heart), or in a Siege the holding by
/// its act.
fn ground_name(s: &Sense, heart: &str) -> String {
    if s.world.siege_view().is_none() {
        return heart.to_string();
    }
    holding_name(siege_ground(s))
}

/// What the journal calls the Siege holding at `at`.
fn ground_name_at(s: &Sense, at: Vec2) -> String {
    holding_name(holding_at(s, at))
}

/// The Siege holding at `at`, if any.
fn holding_at<'a>(s: &Sense<'a>, at: Vec2) -> Option<&'a gc_sim::siege::Holding> {
    (s.world.holdings().iter()).find(|h| v2(h.at).distance(at) <= 1.0)
}

/// Whether its side holds the Siege ground at `at`.
fn holds_ground(s: &Sense, at: Vec2) -> bool {
    holding_at(s, at).is_some_and(|h| friendly(s, h.holder))
}

fn holding_name(h: Option<&gc_sim::siege::Holding>) -> String {
    match h {
        Some(h) if h.last => "the last objective".to_string(),
        Some(h) => format!("the ground of act {}", h.act),
        None => "the ground".to_string(),
    }
}

/// The ground the army goes to hold: the Titan's Heart, or in a Siege
/// (docs/48) the holding it fights for now (see [`siege_ground`]).
fn ground(s: &Sense) -> Option<gc_sim::HeartView> {
    if s.world.siege_view().is_none() {
        return s.world.heart();
    }
    let pick = siege_ground(s)?;
    Some(gc_sim::HeartView {
        at: pick.at,
        unlock: 0,
        open: true,
        // Ground of its own being taken back is ground to go and keep, as
        // if nobody held it.
        held: (pick.holder)
            .filter(|_| !rival_taking(s, pick))
            .map(|p| (p, pick.since)),
        pace: HeartPace::Counting,
        hold: gc_sim::HEART_HOLD_TICKS,
    })
}

/// The holding a Siege's army fights for now. An attacker holding the
/// last objective stays there; else it turns back for ground of its own
/// the defenders are taking back (past the first act), the furthest in
/// first; else it goes for the first holding its side doesn't hold, act
/// by act (the last objective last), within an act open ground first and
/// then the nearest. A defender goes to take back what the
/// attackers hold, the last objective first, then the holding furthest in.
fn siege_ground<'a>(s: &Sense<'a>) -> Option<&'a gc_sim::siege::Holding> {
    let siege = s.world.siege_view()?;
    let holdings = s.world.holdings();
    if siege.attacks(s.party) {
        (holdings.iter().find(|h| h.last && friendly(s, h.holder)))
            .or_else(|| {
                (holdings.iter())
                    .filter(|h| rival_taking(s, h) && h.act > 1)
                    .max_by_key(|h| h.act)
            })
            .or_else(|| {
                // Within an act, open ground before the defenders' own,
                // then the nearest its army: a dam deep in their lines
                // waits till the act's open ground is taken.
                let (sum, n) = (s.view.regiments.iter())
                    .filter(|r| r.owner == s.party)
                    .fold((Vec2::ZERO, 0.0), |(p, n), r| (p + r.pos, n + 1.0));
                let from = (n > 0.0).then(|| sum / n);
                let far = |h: &gc_sim::siege::Holding| from.map_or(0.0, |f| v2(h.at).distance(f));
                (holdings.iter())
                    .filter(|h| !friendly(s, h.holder))
                    .min_by(|a, b| {
                        (a.last, a.act, a.holder.is_some())
                            .cmp(&(b.last, b.act, b.holder.is_some()))
                            .then_with(|| far(a).total_cmp(&far(b)))
                    })
            })
    } else {
        // A defender holds the first act to delay, not to the death: what
        // the attackers take of it stays theirs (docs/48, "Computer
        // players"), and the army keeps to the works behind.
        let first = holdings.iter().map(|h| h.act).min().unwrap_or(0);
        (holdings.iter())
            .filter(|h| h.holder.is_some() && !h.locked && !friendly(s, h.holder))
            .filter(|h| h.act > first || h.last)
            .max_by_key(|h| (h.last, h.act))
    }
}

/// A fighting regiment of an ally's (see [`fights`]; a creep is nobody's
/// ally).
fn ally_fighter(s: &Sense, r: &Seen) -> bool {
    r.owner != s.party && !s.view.hostile(s.party, r.owner) && !r.broken() && fights(s, r)
}

/// Whether a besieger's army and each ally's are gathered to set out for
/// the ground at `at` together (see [`GATHERED`]): most of each army's
/// fighters at the rally point `rally` (or up at the ground already, an
/// ally's attack to join), not strung out along the road back from
/// refilling or a lost fight, nor still off on an attack of their own.
/// Allies count once their side holds ground, and so shares a rally point
/// (see [`siege_rally`]); before that each gathers by its own home.
fn together(s: &Sense, army: &[&Seen], at: Vec2, rally: Vec2) -> bool {
    let gathered = |rs: &[&Seen]| {
        let near = (rs.iter())
            .filter(|r| r.pos.distance(rally) <= GATHER_REACH || r.pos.distance(at) <= AT_GROUND)
            .count();
        near as f32 >= GATHERED * rs.len() as f32
    };
    let own: Vec<&Seen> = (army.iter().copied())
        .filter(|r| !siege_engine(s, r))
        .collect();
    if !gathered(&own) {
        return false;
    }
    if siege_rally(s).is_none() {
        return true;
    }
    let mut allies: Vec<&Seen> = (s.view.regiments.iter())
        .filter(|r| ally_fighter(s, r))
        .collect();
    allies.sort_by_key(|r| r.owner);
    allies.chunk_by(|a, b| a.owner == b.owner).all(gathered)
}

/// Where its own buildings going up stand (each tile of a siege ramp's).
fn going_up<'a>(s: &Sense<'a>) -> impl Iterator<Item = Vec2> + use<'a> {
    let party = s.party;
    (s.world.structures().into_iter())
        .flat_map(gc_sim::structures::Structures::iter)
        .filter(move |v| v.owner == party && !v.finished())
        .map(|v| v2(v.centre()))
}

/// The last objective of a Siege it defends, while the attackers hold it:
/// they win once they have held it a while, so nothing else matters.
fn last_stand(s: &Sense) -> Option<Vec2> {
    (s.defending().then(|| siege_ground(s)).flatten())
        .filter(|h| h.last)
        .map(|h| v2(h.at))
}

/// Whether a Siege's defender goes out from its line to take back the
/// ground at `at` with `army` (docs/48, "Computer players"): the last
/// objective always, since losing it loses the Siege; other ground only
/// when the fight there looks winnable, or it holds its line and lets the
/// attackers come on under its towers. Anyone else always goes.
fn dares_retake(s: &Sense, army: &[&Seen], at: Vec2) -> bool {
    if !s.defending() || last_stand(s).is_some() {
        return true;
    }
    // Those out of sight count where it guesses they went.
    let theirs: Vec<&Seen> = spymaster::enemy_army(s)
        .filter(|r| spymaster::may_be_within(s, r, at, RETAKE_REACH))
        .collect();
    spymaster::odds(s, army.iter().copied(), theirs) >= ODDS_NEEDED
}

/// Where the army gathers in a Siege (docs/48, stage 5): at the front,
/// not at home, so what it trains joins it there. An attacker gathers at
/// the holding its side holds nearest the ground it fights for next (its
/// forward camp) that is clear of the fortress's works, or at a camp on
/// the road there when that is far off (see
/// [`siegework::camp_on_the_way`]); a defender at its line, the holding of
/// the innermost acts' outermost it still holds (the first act is left to
/// delay with its forts), the one nearest the attackers. `None` before an
/// attacker holds anything, or outside a Siege.
fn siege_rally(s: &Sense) -> Option<Vec2> {
    let siege = s.world.siege_view()?;
    let holdings = s.world.holdings();
    let held = || held_ground(s);
    let nearest = |to: Vec2| {
        move |a: &&gc_sim::siege::Holding, b: &&gc_sim::siege::Holding| {
            v2(a.at).distance(to).total_cmp(&v2(b.at).distance(to))
        }
    };
    let at = if siege.attacks(s.party) {
        let next = v2(ground(s)?.at);
        let clear = held().filter(|h| siegework::clear_of_works(s, v2(h.at)));
        let held = v2(clear
            .min_by(nearest(next))
            .or_else(|| held().min_by(nearest(next)))?
            .at);
        let camp = siegework::camp_on_the_way(s, held, next).unwrap_or(held);
        return Some(s.terrain.clamp(camp, 4.0));
    } else {
        let first = holdings.iter().map(|h| h.act).min()?;
        let foes: Vec<&Seen> = (s.view.regiments.iter()).filter(|r| is_foe(s, r)).collect();
        let toward = if foes.is_empty() {
            super::nearest_other_start(s, v2(holdings.first()?.at))?
        } else {
            centroid(&foes)
        };
        let inner = held().filter(|h| h.act > first);
        let line = inner.clone().map(|h| h.act).min()?;
        inner.filter(|h| h.act == line).min_by(nearest(toward))?.at
    };
    Some(s.terrain.clamp(v2(at), 4.0))
}

/// Who holds the Heart: `Some(true)` an enemy, `Some(false)` its own side
/// or a friend, `None` nobody.
fn heart_held_by_enemy(s: &Sense) -> Option<bool> {
    heart_holder(s).map(|(enemy, _)| enemy)
}

/// Whether an enemy holds the Heart, and the tick it has held it since. A
/// hold nobody stands on is nobody's, and one of its own that is contested
/// is still to be fought for.
fn heart_holder(s: &Sense) -> Option<(bool, u32)> {
    let heart = ground(s)?;
    let (p, since) = heart.held?;
    let enemy = s.view.rival(s.party, p);
    match heart.pace {
        HeartPace::Counting => Some((enemy, since)),
        HeartPace::Contested => enemy.then_some((enemy, since)),
        HeartPace::Slipping => None,
    }
}

/// Whether fighters of two enemy sides hostile to each other stand near
/// the open Heart, as far as it sees.
fn brawl_at_heart(s: &Sense) -> bool {
    let Some(h) = ground(s).filter(|h| h.open) else {
        return false;
    };
    let at = v2(h.at);
    let mut sides = s
        .view
        .regiments
        .iter()
        .filter(|r| r.pos.distance(at) <= BRAWL_REACH && !r.broken() && is_foe(s, r))
        .map(|r| r.owner);
    // Allies there together are taking it, not fighting for it.
    sides
        .next()
        .is_some_and(|first| sides.any(|o| s.view.rival(first, o)))
}

/// Whether an enemy has held the Heart (held as `holder` says, from
/// [`heart_holder`]) for [`HEART_ALARM`] or more.
///
/// The alarm comes no sooner once the Titan wakes and a shorter hold wins
/// (but see [`lone_alarm`]): armies that all turned back sooner did no
/// better at ending matches (docs/50-next-level.md, DESIGN-15).
fn heart_alarm(s: &Sense, holder: Option<(bool, u32)>) -> bool {
    held_for(s, holder, HEART_ALARM)
}

/// Whether an enemy has held the Heart for `ticks` or more.
fn held_for(s: &Sense, holder: Option<(bool, u32)>, ticks: u32) -> bool {
    holder.is_some_and(|(enemy, since)| enemy && s.world.tick_count() >= since + ticks)
}

/// Whether an attack under way turns for the Heart, standing as `heart`
/// gives it: an enemy holding it a while (against one enemy, at all) wins
/// unless it is stopped, and an army near its fullest goes to hold it.
fn heart_comes_first(s: &Sense, heart: HeartNow) -> bool {
    heart_alarm(s, heart_holder(s))
        || heart.enemy_holds && spymaster::enemies(s).len() < 2
        || near_limit(s)
}

/// Whether an enemy has held the Heart a while (see [`heart_alarm`]) and
/// it knows of no other enemy: nobody else will stop them. A third of the
/// hold that wins is a while when that is shorter, or the last hold of all,
/// a minute, would be over before it looked up.
fn lone_alarm(s: &Sense, holder: Option<(bool, u32)>) -> bool {
    let alarm = ground(s).map_or(HEART_ALARM, |h| HEART_ALARM.min(h.hold / 3));
    held_for(s, holder, alarm) && spymaster::enemies(s).len() < 2
}

fn we_hold_heart(s: &Sense) -> bool {
    heart_held_by_enemy(s) == Some(false)
}

/// Whether `r` is a siege engine of a Siege's attacker (see
/// [`Marshal::siege_works`]): it hurts no regiment, so it keeps out of
/// battles.
fn siege_engine(s: &Sense, r: &Seen) -> bool {
    s.kit.unit(r.unit).is_some_and(|k| k.unit.engine.is_some()) && s.besieging()
}

/// Whether `r` is a siege tower.
fn siege_tower(s: &Sense, r: &Seen) -> bool {
    (s.kit.unit(r.unit)).is_some_and(|k| k.unit.engine == Some(Engine::Tower))
}

/// Where each enemy regiment it sees on a wall stands, with the first
/// wall tile it holds: what its foot climb to.
fn enemy_walls_held(s: &Sense) -> Vec<(Vec2, StructureHandle)> {
    s.view
        .regiments
        .iter()
        .filter(|r| s.view.rival(s.party, r.owner) && s.world.on_wall(r.handle))
        .filter_map(|r| Some((r.pos, *s.world.wall_tiles(r.handle).first()?)))
        .collect()
}

/// For a Siege's defender who knows walls, where the attackers' fighters
/// within [`MAN_EARLY`] of a walkway of its own are, the nearest first.
fn besiegers(s: &Sense) -> Vec<Vec2> {
    if !s.defending() || !walls::uses(s) {
        return Vec::new();
    }
    let own = walls::own(s);
    let mut near: Vec<(f32, Vec2)> = (s.view.regiments.iter())
        .filter(|r| s.view.rival(s.party, r.owner) && fights(s, r) && !r.broken())
        .filter_map(|r| {
            let d = (own.iter().filter(|p| p.walkway))
                .map(|p| p.at.distance(r.pos))
                .min_by(f32::total_cmp)?;
            (d <= MAN_EARLY).then_some((d, r.pos))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().map(|n| n.1).collect()
}

/// For a Siege's defender who knows walls, the ground whose walls it mans
/// before it has seen anyone: that of the earliest act its side still
/// holds, among those with a walkway of its own within [`MAN_EARLY`].
fn outer_walls(s: &Sense) -> Option<Vec2> {
    if !s.defending() || !walls::uses(s) {
        return None;
    }
    let own = walls::own(s);
    let walled = |at: Vec2| (own.iter()).any(|p| p.walkway && p.at.distance(at) <= MAN_EARLY);
    (s.world.holdings().iter())
        .filter(|h| friendly(s, h.holder) && walled(v2(h.at)))
        .min_by_key(|h| (h.last, h.act))
        .map(|h| v2(h.at))
}

/// How long a regiment `far` tiles off its wall has to walk there, before
/// its time to climb starts: a slow march, and not the straightest.
fn walk_ticks(far: f32) -> u32 {
    (far * gc_sim::TICKS_PER_SECOND as f32) as u32
}

/// An enemy regiment worth fighting: not a worker.
/// A creep counts only once it is fighting one of this side's regiments:
/// camps are left to the creeper (see [`super::creeper`]), and a camp
/// fighting someone else is their business.
fn is_foe(s: &Sense, r: &Seen) -> bool {
    let creep_in_fight = s.view.is_world(r.owner)
        && s.view.hostile(s.party, r.owner)
        && (s.world.regiments.foe_of(r.handle))
            .and_then(|f| s.world.regiments.get(f))
            .is_some_and(|f| f.owner == s.party);
    (s.view.rival(s.party, r.owner) || creep_in_fight) && !s.kit.all_workers.contains(&r.unit)
}

/// The rally point: in front of home, towards the nearest other start.
fn rally_point(s: &Sense, home: Vec2) -> Vec2 {
    let toward = super::nearest_other_start(s, home).unwrap_or(home + Vec2::Y);
    let p = home + (toward - home).normalize_or(Vec2::Y) * RALLY_OUT;
    s.terrain.clamp(p, 4.0)
}

/// Enemies at its buildings.
struct Threat {
    /// Their middle.
    at: Vec2,
    /// Some are at a building at home, not an outlying one.
    at_home: bool,
    /// Their supply.
    supply: f32,
    /// Worth the whole army: a good part of its strength. A few passing by
    /// an outlying building are left to the buildings and the regiments at
    /// the rally point.
    serious: bool,
}

/// The enemies it sees at its buildings, if any.
fn threat_to_home(s: &Sense, army: &[&Seen], home: Option<Vec2>) -> Option<Threat> {
    let st = s.world.structures()?;
    // Each of its buildings, and whether it is at home (an expansion
    // hall, even the Brood's Hive, is not).
    let mine: Vec<(Vec2, bool)> = st
        .iter()
        .filter(|v| v.owner == s.party)
        .filter(|v| {
            st.buildings()
                .get(usize::from(v.building))
                // Its dams draw the defence like its buildings do.
                .is_none_or(|b| !spymaster::is_works(b.role) || b.role == Role::Dam)
        })
        .map(|v| {
            let at = v2(v.centre());
            (at, home.is_some_and(|h| h.distance(at) <= THREAT))
        })
        .collect();
    let mut at_home = false;
    let near: Vec<&Seen> = s
        .view
        .regiments
        .iter()
        .filter(|r| is_foe(s, r) && !r.broken())
        .filter(|r| {
            let mut close = false;
            for &(b, home) in &mine {
                if b.distance(r.pos) <= THREAT {
                    close = true;
                    at_home |= home;
                }
            }
            close
        })
        .collect();
    let theirs: u32 = near.iter().map(|r| u32::from(r.models)).sum();
    let ours: u32 = army.iter().map(|r| u32::from(r.models)).sum();
    let share = if at_home { HOME_SHARE } else { THREAT_SHARE };
    (!near.is_empty()).then(|| Threat {
        at: centroid(&near),
        at_home,
        supply: s.kit.supply_of(near.iter().copied()),
        serious: theirs as f32 >= share * ours as f32,
    })
}

/// March `regiments` to `to` as brigade `brigade` (see
/// [`gc_sim::brigades`]), to stand there facing `face` in rows of
/// [`ROW_MOST`] abreast, at the pace of the slowest; `hunt`: as an
/// attack-move, fighting what they meet on the way.
fn march(
    s: &Sense,
    regiments: &[&Seen],
    to: Vec2,
    face: Vec2,
    wants: &mut Vec<Want>,
    brigade: u8,
    hunt: bool,
) {
    march_at(s, regiments, to, face, wants, brigade, hunt, ROUTINE);
}

/// [`march`] at `priority`: a march that mustn't wait on orders a long
/// fight keeps spending (see [`ROUTINE`]) goes above it.
#[allow(clippy::too_many_arguments)]
fn march_at(
    s: &Sense,
    regiments: &[&Seen],
    to: Vec2,
    face: Vec2,
    wants: &mut Vec<Want>,
    brigade: u8,
    hunt: bool,
    priority: u8,
) {
    if regiments.is_empty() {
        return;
    }
    let pace = regiments
        .iter()
        .map(|r| s.view.pace(r))
        .fold(f32::MAX, f32::min);
    let right = right_of(face);
    // The foremost fill the first row, and each keeps its place in its
    // row by how far right it stands: nobody crosses another's way.
    let mut order: Vec<&&Seen> = regiments.iter().collect();
    order.sort_by(|a, b| b.pos.dot(face).total_cmp(&a.pos.dot(face)));
    for (row, line) in order.chunks_mut(ROW_MOST).enumerate() {
        line.sort_by(|a, b| a.pos.dot(right).total_cmp(&b.pos.dot(right)));
        let n = line.len() as f32;
        for (i, r) in line.iter().enumerate() {
            let across = (i as f32 - (n - 1.0) / 2.0) * ABREAST;
            let back = row as f32 * ROW_BEHIND;
            let spot = s.terrain.clamp(to + right * across - face * back, 2.0);
            wants.push(Want {
                regiment: r.handle,
                act: Act::Move {
                    to: spot,
                    facing: Some(face),
                    pace,
                    hunt,
                },
                priority,
                group: brigade_group(brigade),
            });
        }
    }
}

/// Since when an army marching on `at` has come no nearer than the
/// nearest it came (by [`NEARER`]), with its middle `d` from it now, kept
/// in `slot` (a fight on the way isn't being held up, so `fighting`
/// restarts the count).
fn no_nearer_since(
    slot: &mut Option<(Vec2, f32, u32)>,
    at: Vec2,
    d: f32,
    fighting: bool,
    now: u32,
) -> u32 {
    let (best, since) = match *slot {
        Some((a, best, since)) if a == at && d > best - NEARER => {
            (best, if fighting { now } else { since })
        }
        _ => (d, now),
    };
    *slot = Some((at, best, since));
    since
}

fn centroid(rs: &[&Seen]) -> Vec2 {
    crate::captain::helpers::centroid(rs)
}

fn centroid_of(view: &Perception, hs: &[RegimentHandle]) -> Option<Vec2> {
    let rs: Vec<&Seen> = hs.iter().filter_map(|h| view.get(*h)).collect();
    (!rs.is_empty()).then(|| centroid(&rs))
}

/// Whether at least half the soldiers of `out` are by the battle at `at`: a
/// few who meet the enemy ahead of the rest, and lose, don't turn the whole
/// army round.
fn most_are_at<'a>(out: impl Iterator<Item = &'a Seen>, at: Vec2) -> bool {
    let (mut by, mut all) = (0u32, 0u32);
    for r in out {
        let soldiers = u32::from(r.models);
        all += soldiers;
        if r.pos.distance(at) <= BATTLE_REACH {
            by += soldiers;
        }
    }
    by > 0 && by * 2 >= all
}

/// Whether an attack has cost too much and falls back: down to less than
/// [`FALL_BACK_SHARE`] of the soldiers it set out with (`left` of
/// `set_out_with`), or nobody out on it any more (all pulled out to refill,
/// say), which no share of a tally tells.
fn cost_too_much(out: &[RegimentHandle], left: u32, set_out_with: u32) -> bool {
    out.is_empty() || (left as f32) < FALL_BACK_SHARE * set_out_with as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attack_over_a_moat_goes_for_the_gate_or_waits_for_a_place_filled_in() {
        use crate::conquest::moats::tests::{TARGET, moated};
        use crate::difficulty::Difficulty;
        let wants = |gate: bool| {
            let (mut bed, foot, engine) = moated(gate);
            // Off to the side, clear of the causeway.
            let more = bed.regiment(0, crate::conquest::testbed::FOOT, (38, 70));
            let s = bed.sense(Difficulty::General);
            let mut m = Marshal::new(0, 4, 100);
            let going: Vec<&Seen> = ([foot, more, engine].iter())
                .filter_map(|&h| s.view.get(h))
                .collect();
            m.knock_down(&s, &going, TARGET, false);
            let gate = bed.at((47, 59));
            let house = bed.at((48, 56));
            assert!(house.is_some());
            let sent: Vec<_> = (m.wants.iter())
                .map(|w| match w.act {
                    Act::Siege(t) => (w.regiment, Some(t)),
                    _ => (w.regiment, None),
                })
                .collect();
            (sent, gate, house, foot)
        };
        let (sent, gate, house, _) = wants(true);
        assert_eq!(sent.len(), 3);
        assert!(gate.is_some() && sent[0].1 == gate, "{sent:?}");
        // (The hall on their own side of it is anyone's.)
        assert!(sent.iter().all(|w| w.1 != house), "{sent:?}");
        // With no way over, one works and the others wait.
        let (sent, _, _, foot) = wants(false);
        let at_work: Vec<_> = sent.iter().filter(|w| w.1.is_some()).collect();
        assert_eq!((sent.len(), at_work.len()), (3, 1), "{sent:?}");
        assert_eq!(at_work[0].0, foot);
    }

    #[test]
    fn walls_wide_enough_get_two_ranks_and_the_stretch_by_the_gate_comes_first() {
        use crate::conquest::testbed::{ARCHER, Bed, CASTLE, FOOT, Land, STONE};
        use crate::difficulty::Difficulty;
        let sent = |wall: u16, level: Difficulty| {
            let mut bed = Bed::new(Land::default());
            bed.wall_across(0, wall, 36, 47);
            let men: Vec<_> = [ARCHER, FOOT, ARCHER, FOOT]
                .iter()
                .enumerate()
                .map(|(i, &u)| bed.regiment(0, u, (30 + 10 * i as i32, 24)))
                .collect();
            bed.run(1);
            let s = bed.sense(level);
            let army: Vec<&Seen> = men.iter().filter_map(|&h| s.view.get(h)).collect();
            let threat = Vec2::new(42.5, 40.5);
            let up = Marshal::new(0, 4, 100).ranks(&s, &army, threat);
            (men, up)
        };
        let (men, up) = sent(CASTLE, Difficulty::General);
        assert_eq!(up.len(), 4, "{up:?}");
        // Archers and foot on the same piece, by the gate.
        assert_eq!(up[0].1, up[1].1);
        assert_eq!(up[0].1, Vec2::new(46.5, 36.5));
        assert!([men[0], men[2]].contains(&up[0].0) && [men[1], men[3]].contains(&up[1].0));
        assert_eq!(up[2].1, up[3].1);
        assert!(up[2].1.distance(up[0].1) >= STRETCH);
        assert_eq!(sent(CASTLE, Difficulty::Veteran).1.len(), 2);
        // On a narrow one, one to a piece; a Recruit as he always did.
        let (_, up) = sent(STONE, Difficulty::General);
        assert!(up.len() == 2 && up[0].1 != up[1].1, "{up:?}");
        let (men, up) = sent(CASTLE, Difficulty::Recruit);
        assert_eq!(up.len(), 2);
        assert_eq!((up[0].0, up[0].1.x), (men[0], 42.5));
    }

    #[test]
    fn a_few_ahead_of_the_army_do_not_turn_it_round() {
        let army = |ahead: u32| -> Vec<Seen> {
            (0..6)
                .map(|i| Seen::stub(i, if i < ahead { 0.0 } else { 100.0 }, 0.0))
                .collect()
        };
        assert!(!most_are_at(army(2).iter(), Vec2::ZERO));
        assert!(most_are_at(army(3).iter(), Vec2::ZERO));
        assert!(most_are_at(army(6).iter(), Vec2::ZERO));
        assert!(!most_are_at([].iter(), Vec2::ZERO));
    }

    #[test]
    fn an_attack_with_nobody_left_out_falls_back() {
        // Every regiment left to refill, running the tally down to
        // nothing: no share of nothing is ever short, yet nobody is out,
        // so it falls back.
        assert!(cost_too_much(&[], 0, 0));
        let out = [RegimentHandle {
            index: 0,
            generation: 0,
        }];
        assert!(!cost_too_much(&out, 40, 40));
    }

    /// Enemies at an outlying building leave an army on an open Heart that
    /// nobody holds be; but an army out on a raid (which leaves the Heart
    /// be) goes home to defend it, so a raid set off with such a threat
    /// about keeps the building rather than leaving it to fall.
    #[test]
    fn an_outlying_threat_calls_a_raid_home_but_not_an_army_on_the_heart() {
        let open = HeartNow {
            to_take: Some(Vec2::ZERO),
            enemy_holds: false,
            we_hold: false,
        };
        assert!(!defends(false, true, true, || open));
        // Raiding, it leaves the Heart be (nobody has held it a while).
        let raided = HeartNow {
            to_take: None,
            ..open
        };
        assert!(defends(false, false, true, || raided));
        // At home, it always defends.
        assert!(defends(true, true, true, || open));
    }

    /// A raid leaves the Heart be unless a lone enemy has held it a while;
    /// an army not raiding minds it as it always did.
    #[test]
    fn a_raid_minds_the_heart_only_for_a_lone_holder() {
        let at = Some(Vec2::ZERO);
        // Not raiding: an open Heart is to take and the alarm is not asked.
        let h = HeartNow::gated(at, None, false, || panic!("not asked"));
        assert_eq!(h.to_take, at);
        // Raiding: left be, unless the lone alarm rings.
        assert_eq!(HeartNow::gated(at, None, true, || false).to_take, None);
        assert_eq!(HeartNow::gated(at, None, true, || true).to_take, at);
        let held = HeartNow::gated(at, Some(true), true, || false);
        assert!(!held.enemy_holds && held.to_take.is_none());
        let held = HeartNow::gated(at, Some(true), true, || true);
        assert!(held.enemy_holds && held.to_take == at);
        // Its own side holds it: nothing to take, nothing asked.
        let ours = HeartNow::gated(at, Some(false), true, || panic!("not asked"));
        assert!(ours.we_hold && ours.to_take.is_none() && !ours.enemy_holds);
    }

    #[test]
    fn the_heart_stalemate_waits_until_the_defence_is_over() {
        let mut m = Marshal::new(0, 0, 60);
        m.contesting_since = Some(0);
        let now = HEART_PATIENCE + 1;
        m.goal = Goal::Heart(Vec2::ZERO);
        assert!(m.heart_stalemate(now, || HEART_BEATEN));
        m.goal = Goal::Defend(Vec2::ZERO);
        assert!(!m.heart_stalemate(now, || HEART_BEATEN));
        // Beaten back often enough counts the same way.
        m.contesting_since = None;
        m.heart_beaten = HEART_BEATEN;
        assert!(!m.heart_stalemate(now, || HEART_BEATEN));
        m.goal = Goal::Gather;
        assert!(m.heart_stalemate(now, || HEART_BEATEN));
    }
}
