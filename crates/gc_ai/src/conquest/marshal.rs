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

use gc_sim::structures::StructureHandle;
use gc_sim::{HeartPace, PlayerId, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;
use std::cell::OnceCell;

mod aims;
mod answer;
mod heart;
mod mending;
mod siege;
mod threat;
mod wall_men;

use super::beat::Beat;
use super::calls::{Calls, Say};
use super::creeper::Creeper;
use super::loads::Verdict;
use super::menders;
use super::moats::Moats;
use super::pilgrim::Pilgrim;
use super::raider::Raider;
use super::saboteurs::Saboteurs;
use super::scout::Scout;
use super::sovereign::PushPhase;
use super::spymaster::{enemy_buildings, fights};
use super::storm;
use super::walls;
use super::wallwatch::Wallwatch;
use super::withdraw::{self, Withdrawal};
use super::{Sense, spymaster};
use crate::captain::{Captain, Ctx};
use crate::difficulty::Knobs;
use crate::hazards::Hazards;
use crate::orders::{Orders, Want};
use crate::perception::{Perception, Seen, v2};
use crate::river::Crest;

pub(super) use aims::supply_ceiling;
use aims::{capped, raid_target};
use heart::{
    HeartNow, brawl_at_heart, dares_retake, heart_alarm, heart_comes_first, heart_holder,
    holding_at, holding_name, holds_ground, keeps_home, last_stand, rival_taking, we_hold_heart,
};
use siege::{
    besieging_wave, draws_off, held_ground, siege_engine, siege_ground, siege_rally, together,
};
use threat::{
    Threat, centroid, centroid_of, cost_too_much, is_foe, march, march_at, most_are_at,
    no_nearer_since, rally_point, threat_to_home,
};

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
/// How far from the ground it holds a Siege's defender fights, tiles: short
/// of the attackers' own base, which it would otherwise shut them up in.
const LEASH: f32 = 28.0;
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
/// The odds below which a timing push stays home.
const PUSH_ODDS: f32 = -0.15;
/// An attacking army this many times the enemies' supply about a battle
/// sends only some to it: those nearest, about [`SENT_SHARE`] times their
/// supply and at least [`SENT_FEWEST`] regiments.
const OVERWHELM: f32 = 4.0;
const SENT_SHARE: f32 = 2.0;
const SENT_FEWEST: usize = 3;
/// Seconds without a threat at home before an attack sets out again:
/// enemies going to and fro at the edge of its ground turned a whole army
/// round every few seconds.
const CALM: u32 = 12;
const HEART_SCREEN: f32 = 11.0;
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
/// Within this many tiles of its target the army goes for the buildings.
const AT_TARGET: f32 = 20.0;
const STUCK_TICKS: u32 = 60 * TICKS_PER_SECOND;
const GIVE_UP_TICKS: u32 = 5 * 60 * TICKS_PER_SECOND;
/// The share of those knocking a base down that may climb its walls.
const CLIMBERS_SHARE: usize = 2;
const CLIMB_GRACE: u32 = 45;
/// How near its walls attackers must come for a Siege's defender to man
/// them, in tiles: far enough that its men are up before the ladders are.
const MAN_EARLY: f32 = 30.0;
/// A regiment sent onto a wall (its own to man, or an enemy's to climb)
/// that is not up it after this many seconds is given up on: it is kept
/// off walls till the fight ends and does something else.
const WALL_GRACE: u32 = 20;
/// Regiments within this many tiles of the rally point are waiting there.
const WAITING: f32 = 20.0;
const GATHER_MOST: u32 = 45 * TICKS_PER_SECOND;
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

/// One out on an attack goes back to reinforce below this share.
const MEND_OUT_BELOW: f32 = 0.5;
/// What it notes when it gives up a fight before it has cost it the army.
const DRAWING_OFF: &str = "This fight is lost: drawing off";
/// Reinforcements at the rally point set out to join the attack once there
/// are this many regiments.
const REINFORCE: usize = 3;
/// Supply in fighters it attacks with at the start, what it adds each
/// minute, and the most it waits for.
const FIRST_WAVE: f32 = 16.0;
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
    /// Whether a Siege's attackers are near its walls (see [`siege::besiegers`]).
    besieged: bool,
    /// Whether it keeps men on its walls in a Siege: against attackers near
    /// them, or before any show (see [`siege::outer_walls`]).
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

/// A fighting regiment of an ally's (see [`fights`]; a creep is nobody's
/// ally).
fn ally_fighter(s: &Sense, r: &Seen) -> bool {
    r.owner != s.party && !s.view.hostile(s.party, r.owner) && !r.broken() && fights(s, r)
}

#[cfg(test)]
mod tests {
    use super::heart::defends;
    use super::*;
    use crate::conquest::marshal::heart::HEART_PATIENCE;
    use crate::conquest::marshal::wall_men::STRETCH;
    use crate::orders::Act;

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
