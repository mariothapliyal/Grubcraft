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
use gc_sim::siege_kit::Engine;
use gc_sim::structures::{Role, StructureHandle};
use gc_sim::{MoraleState, PlayerId, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;
use std::cell::OnceCell;

use super::creeper::Creeper;
use super::pilgrim::Pilgrim;
use super::raider::Raider;
use super::scout::Scout;
use super::sovereign::{self, PushPhase};
use super::spymaster::{Sighted, enemy_buildings};
use super::{Sense, spymaster};
use crate::captain::{Captain, Ctx};
use crate::difficulty::Knobs;
use crate::orders::{Act, Orders, ROUTINE, Want, brigade_group};
use crate::perception::{Class, Perception, Seen, right_of, to_fx_vec, v2};
use crate::personality::Personality;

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
/// Odds so good it attacks before its wave is full.
const ODDS_STRIKE: f32 = 0.5;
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
/// Supply short of its current cap that counts as capped.
const CAP_SLACK: u32 = 8;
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
/// In a Siege, the fortifications within this many tiles of the ground an
/// attacker fights for are what its siege kit's pieces go to work on.
const WORKS_REACH: f32 = 45.0;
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
/// Enemies this near home are met from its raised walls, in tiles: up to
/// [`WALL_MEN`] of its archers (or foot) man the stretch nearest them,
/// within [`MAN_REACH`] of them.
const MAN_HOME: f32 = 30.0;
const MAN_REACH: f32 = 16.0;
const WALL_MEN: usize = 2;
/// A regiment sent onto a wall (its own to man, or an enemy's to climb)
/// that is not up it after this many seconds is given up on: it is kept
/// off walls till the fight ends and does something else.
const WALL_GRACE: u32 = 20;
/// A start counts as looked at once a regiment comes this near it.
const SCOUTED: f32 = 14.0;
/// Regiments within this many tiles of the rally point are waiting there.
const WAITING: f32 = 20.0;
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
}

impl Goal {
    pub fn name(&self) -> &'static str {
        match self {
            Goal::Gather => "gathering",
            Goal::Defend(_) => "defending",
            Goal::Attack(_) => "attacking",
            Goal::Heart(_) => "holding the Heart",
            Goal::Seep(_) => "contesting a Bloodseep",
        }
    }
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
    next_think: u32,
    next_look: u32,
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
    /// Regiments at home sent to stand by a reinforcement point until they
    /// are back to full strength (see [`gc_sim::reinforce`]).
    mending: Vec<RegimentHandle>,
    /// After falling back, it gathers until this tick before setting out.
    regroup_until: u32,
    /// Since when it has gone for the Heart without holding it.
    contesting_since: Option<u32>,
    /// Times it has been beaten back from the Heart since it last raided.
    heart_beaten: u8,
    /// Until this tick it raids and leaves the Heart alone.
    raid_until: u32,
    /// It has set out on an attack or for the Heart: its opening's first
    /// wave is spent.
    attacked: bool,
    /// The building it marches on, the nearest its army's middle has come
    /// to it, and since when it has come no nearer.
    approach: Option<(Vec2, f32, u32)>,
    /// Buildings it could not get at, and until when it leaves them be.
    given_up: Vec<(Vec2, u32)>,
    orders: Orders,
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
    /// Holds regiments short of a ford a flood's crest will cut.
    pub fordwatch: super::fordwatch::Fordwatch,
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
            next_think: 0,
            next_look: 0,
            goal: Goal::Gather,
            rally: None,
            out: Vec::new(),
            set_out_with: 0,
            scouted: Vec::new(),
            battle: None,
            holders: Vec::new(),
            manning: Vec::new(),
            climbing: Vec::new(),
            off_walls: Vec::new(),
            mending: Vec::new(),
            regroup_until: 0,
            contesting_since: None,
            heart_beaten: 0,
            raid_until: 0,
            attacked: false,
            approach: None,
            given_up: Vec::new(),
            orders: Orders::new(party, reaction_ticks, orders_per_minute),
            wants: Vec::new(),
            battle_wants: Vec::new(),
            scout: Scout::default(),
            raider: Raider::default(),
            creeper: Creeper::default(),
            pilgrim: Pilgrim::default(),
            fordwatch: Default::default(),
            belief: Vec::new(),
            odds: Vec::new(),
            wave: None,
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
        let due = s.now >= self.next_look
            || s.now >= self.next_think
            || self.battle.as_ref().is_some_and(|b| s.now >= b.next_think);
        if !due {
            self.orders.release(s.now, out);
            return;
        }
        self.next_look = s.now + LOOK_TICKS;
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
        if s.now >= self.next_think {
            self.rally_off_the_plain(c, s, &fighters);
            let waiting = self.waiting(&fighters);
            self.scout.update(s, &fighters, &waiting, self.rally, home);
            // The raiders are called back to defend home, and for a timing
            // push (and not sent out as one nears).
            let recall = matches!(self.goal, Goal::Defend(_)) || s.push_phase() != PushPhase::None;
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
            for note in self.creeper.update(s, &waiting, self.rally, recall) {
                c.journal.note(s.now, note);
            }
            let waiting: Vec<&Seen> = waiting
                .into_iter()
                .filter(|r| !self.creeper.regiments().contains(&r.handle))
                .collect();
            for note in self.pilgrim.update(s, &waiting, self.rally, recall) {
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
        // walls (see `siege_works`) and out of the Captain's battles.
        let fighting: Vec<&Seen>;
        let fighting = if s.besieging() {
            fighting = (army.iter().copied())
                .filter(|r| !siege_engine(s, r))
                .collect();
            &fighting
        } else {
            &army
        };
        if fighting.is_empty() {
            self.battle = None;
        } else {
            self.battle(c, s, fighting, &lent);
        }
        if s.now >= self.next_think {
            self.next_think = s.now + THINK_TICKS;
            self.wants.clear();
            self.decide(c, s, &army, home);
            // The Captain has those in the battle (in a lull too: the army
            // waits a moment to see if the enemy comes back).
            if let Some(b) = self.battle.as_ref() {
                self.wants.retain(|w| b.view.get(w.regiment).is_none());
            }
            self.scout.steer(s, self.rally, &mut self.wants);
            self.raider.steer(s, &mut self.wants);
            self.creeper.steer(s, &mut self.wants);
            self.pilgrim.steer(s, &mut self.wants);
            for note in self.fordwatch.watch(s, c.crests, &mut self.wants) {
                c.journal.note(s.now, note);
            }
            self.orders.decide(view, &mut self.wants);
        }
        self.orders.release(s.now, out);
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

    /// The regiments it has lent out of the army: its scout, raiders and
    /// creepers.
    fn lent(&self) -> Vec<RegimentHandle> {
        let raiders = self.raider.regiments().iter().copied();
        let creepers = self.creeper.regiments().iter().copied();
        let pilgrim = self.pilgrim.regiments().iter().copied();
        (self.scout.regiment().into_iter())
            .chain(raiders)
            .chain(creepers)
            .chain(pilgrim)
            .collect()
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
                    && !r.engaged
                    && r.pos.distance(rally) <= WAITING
            })
            .collect()
    }

    /// Start, run or end a battle where enemies come near the army.
    fn battle(&mut self, c: &mut Ctx, s: &Sense, army: &[&Seen], lent: &[RegimentHandle]) {
        let view = s.view;
        let party = s.party;
        let near = |p: Vec2| army.iter().any(|r| r.pos.distance(p) <= ENGAGE);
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
        b.captain.press(!matches!(self.goal, Goal::Gather));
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
            self.next_think = 0;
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
        let free = |r: &Seen| {
            s.kit.is_fighter(r.unit)
                && !holders.contains(&r.handle)
                && !manning.iter().any(|m| m.0 == r.handle)
                && !lent.contains(&r.handle)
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
                free(r)
                    && sent.as_ref().is_none_or(|h| h.contains(&r.handle))
                    && !siege_engine(s, r)
            } else {
                !s.kit.all_workers.contains(&r.unit)
            };
            fights && r.pos.distance(at) <= BATTLE_REACH
        });
        self.battle_wants.clear();
        // Every army in a Conquest battle is about this one fight: the team
        // rules for a field of several armies (letting two others fight
        // first) are for a Field Battle.
        let knobs = Knobs {
            team_play: false,
            ..*c.knobs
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
        };
        b.captain.think(&mut ctx, &mut self.battle_wants);
        self.orders.decide(&b.view, &mut self.battle_wants);
    }

    /// Choose the army's goal and march it there.
    fn decide(&mut self, c: &mut Ctx, s: &Sense, army: &[&Seen], home: Option<Vec2>) {
        let Some(rally) = self.rally else { return };
        self.given_up.retain(|&(_, until)| s.now < until);
        // It sets out once its wave is gathered, or with what it has when
        // its supply is full and waiting gains nothing.
        let have = s.kit.supply_of(army.iter().copied());
        let want = self.wave_size(s, c.persona);
        let enough = have >= FIRST_WAVE;
        // Before a timing push it holds the army back while it arms; at
        // the push it goes with everything it has.
        let phase = s.push_phase();
        let (holding, pushing) = (phase == PushPhase::Arming, phase == PushPhase::Due);
        let ready =
            (have >= want || (capped(s) && have >= FIRST_WAVE)) && !holding || pushing && enough;
        self.belief = spymaster::beliefs(s);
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
        if enough
            && !holding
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
        // Enemies at its buildings, and whether they keep the army home.
        let threat = threat_to_home(s, army, home);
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
            }
            self.goal = Goal::Defend(threat);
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
        match self.goal {
            Goal::Gather => {
                // Beaten back, it gathers a while before going again; and it
                // goes to stop an enemy on the Heart only with an army. Two
                // enemies brawling for it are left to wear each other down
                // while it breaks a base: four armies piling onto the Heart
                // and none holding it never ends.
                let regrouped = s.now >= self.regroup_until;
                let heart = heart_now().to_take.filter(|_| {
                    regrouped
                        && if heart_now().enemy_holds {
                            ready || enough
                        } else {
                            ready && !brawl_at_heart(s)
                        }
                });
                let ready = ready && regrouped;
                let seep = seep_to_take(s).filter(|_| regrouped && (ready || enough));
                let set_out = match (heart, seep) {
                    (Some(h), _) => Some((
                        Goal::Heart(h),
                        format!(
                            "Going to take the Titan's Heart with {} regiments",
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
                    (None, None) if regrouped => self
                        .attack_plan(s, c.persona, army, ready, enough)
                        .map(|(t, note)| (Goal::Attack(t), note)),
                    (None, None) => None,
                };
                if let Some((goal, note)) = set_out {
                    self.out = army.iter().map(|r| r.handle).collect();
                    self.set_out_with = soldiers(&self.out);
                    if matches!(goal, Goal::Heart(_)) {
                        self.contesting_since.get_or_insert(s.now);
                    }
                    self.attacked = true;
                    self.goal = goal;
                    c.journal.note(s.now, note);
                }
            }
            Goal::Seep(at) => {
                if cost_too_much(&self.out, soldiers(&self.out), self.set_out_with) {
                    c.journal
                        .note(s.now, "Beaten at the Bloodseep: falling back".to_string());
                    self.goal = Goal::Gather;
                    self.out.clear();
                    self.regroup_until = s.now + REGROUP_TICKS;
                } else if seep_to_take(s) != Some(at) {
                    // Held long enough for the workers to come: home.
                    self.goal = Goal::Gather;
                    self.out.clear();
                }
            }
            Goal::Attack(_) | Goal::Heart(_) => {
                if cost_too_much(&self.out, soldiers(&self.out), self.set_out_with) {
                    c.journal.note(
                        s.now,
                        "The attack has cost too much: falling back".to_string(),
                    );
                    if matches!(self.goal, Goal::Heart(_)) {
                        self.heart_beaten = self.heart_beaten.saturating_add(1);
                    }
                    self.goal = Goal::Gather;
                    self.out.clear();
                    self.regroup_until = s.now + REGROUP_TICKS;
                } else if let Some(heart) = heart_now().to_take.filter(|_| {
                    // An enemy holding the Heart a while (against one
                    // enemy, at all) wins unless it is stopped; otherwise an
                    // attack under way goes on.
                    matches!(self.goal, Goal::Heart(_))
                        || heart_alarm(s, heart_holder(s))
                        || heart_now().enemy_holds && spymaster::enemies(s).len() < 2
                        || near_limit(s)
                }) {
                    if !matches!(self.goal, Goal::Heart(_)) {
                        let note = if heart_now().enemy_holds {
                            "They hold the Heart: going to take it back"
                        } else {
                            "Our army is near its fullest: going to hold the Heart"
                        };
                        c.journal.note(s.now, note.to_string());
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
                    // hold the Bloodseep.
                    let seep = seep_to_take(s)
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
            Goal::Defend(_) => {}
        }
        // Those short of soldiers at home refill first, and neither wait at
        // the rally point nor join an attack till they are full.
        self.pick_mending(s, army);
        // Those out march on the goal; the rest wait at the rally point,
        // and join an attack once there are enough of them.
        let waiting: Vec<&Seen> = army
            .iter()
            .copied()
            .filter(|r| !self.out.contains(&r.handle) && !self.mending.contains(&r.handle))
            .collect();
        if matches!(self.goal, Goal::Attack(_) | Goal::Heart(_) | Goal::Seep(_))
            && waiting.len() >= REINFORCE
            && waiting.iter().all(|r| r.pos.distance(rally) <= WAITING)
        {
            self.out.extend(waiting.iter().map(|r| r.handle));
            self.set_out_with += waiting.iter().map(|r| u32::from(r.models)).sum::<u32>();
        } else if matches!(self.goal, Goal::Attack(_) | Goal::Heart(_)) {
            // A besieger's engines set out for the walls as they come:
            // they wait for no wave (see `siege_works`).
            for r in waiting.iter().filter(|r| siege_engine(s, r)) {
                self.out.push(r.handle);
                self.set_out_with += u32::from(r.models);
            }
        }
        self.man_walls(s, army, home);
        let (going, staying): (Vec<&Seen>, Vec<&Seen>) = army
            .iter()
            .filter(|r| !self.mans(r.handle) && !self.mending.contains(&r.handle))
            .partition(|r| self.out.contains(&r.handle));
        let face = home.map_or(Vec2::Y, |h| (rally - h).normalize_or(Vec2::Y));
        self.send_to_reinforce(s, army);
        march(s, &staying, rally, face, &mut self.wants, 1, false);
        if !matches!(self.goal, Goal::Heart(_)) {
            self.holders.clear();
        }
        if !matches!(self.goal, Goal::Attack(_)) {
            self.climbing.clear();
            self.approach = None;
        }
        if !matches!(self.goal, Goal::Attack(_) | Goal::Defend(_)) {
            self.off_walls.clear();
        }
        match self.goal {
            Goal::Gather => {}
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
            // An attack-move: it fights whoever contests the seep.
            Goal::Seep(at) => {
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
                    let (best, since) = match self.approach {
                        Some((a, best, since)) if a == at && d > best - NEARER => {
                            // A fight on the way isn't being stuck.
                            let since = if self.battle.is_some() { s.now } else { since };
                            (best, since)
                        }
                        _ => (d, s.now),
                    };
                    self.approach = Some((at, best, since));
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

    /// Whether the Heart has become a stalemate to leave for a raid (see
    /// [`Marshal::decide`]): it has gone for the Heart a long while without
    /// holding it, or been beaten back from it `beaten_enough` times, and has
    /// regrouped since it last fell back. Never while it defends its
    /// buildings: the defence keeps the army home, so the raid would not
    /// happen, yet its window would start running out and the stalemate
    /// would be forgotten. It is weighed again once the defence is over.
    fn heart_stalemate(&self, now: u32, beaten_enough: impl FnOnce() -> u8) -> bool {
        !matches!(self.goal, Goal::Defend(_))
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
        // With nowhere to refill, they stay with the army.
        if (self.rally).is_none_or(|at| s.world.reinforce_spot(s.party, to_fx_vec(at)).is_none()) {
            return;
        }
        // A badly cut-up regiment out on an attack, out of the fight and
        // steady (rallied, say), leaves it to refill: it would only be lost.
        // Its men no longer count for the attack, gone or set out with.
        if !matches!(self.goal, Goal::Defend(_)) {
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
                .filter(|r| !self.out.contains(&r.handle))
                .filter(|r| was.contains(&r.handle) || r.strength() < MEND_BELOW)
                // Somewhere this one can refill: the undead only by a
                // finished Reliquary.
                .filter(|r| s.world.can_reinforce(r.handle))
                .filter(|r| s.world.refill_spot(r.handle).is_some())
                .map(|r| r.handle),
        );
    }

    /// Each regiment refilling that isn't in reach of a reinforcement
    /// point yet marches to the nearest one.
    fn send_to_reinforce(&mut self, s: &Sense, army: &[&Seen]) {
        for r in army.iter().filter(|r| self.mending.contains(&r.handle)) {
            // The undead refill by a Reliquary (see `gc_sim::tithe`).
            if s.world.refills_here(r.handle) {
                continue;
            }
            let Some(spot) = s.world.refill_spot(r.handle) else {
                continue;
            };
            self.wants.push(Want {
                regiment: r.handle,
                act: Act::Move {
                    to: s.terrain.clamp(v2(spot), 2.0),
                    facing: None,
                    pace: s.view.pace(r),
                    hunt: false,
                },
                priority: ROUTINE,
                // Each to its own spot: an order of its own.
                group: 0,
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

    /// Where to attack now, if anywhere, and the journal line saying why.
    /// A level that weighs the odds goes for the enemy it has the best odds
    /// against, and sets out only when the odds are good enough for its
    /// caution (or its supply is full, and waiting gains nothing); with
    /// odds that good it goes before its wave is full. The others go when
    /// the wave is `ready`, at the nearest enemy building.
    fn attack_plan(
        &mut self,
        s: &Sense,
        persona: &Personality,
        army: &[&Seen],
        ready: bool,
        enough: bool,
    ) -> Option<(Vec2, String)> {
        let from = centroid(army);
        let full = capped(s);
        if !ready && !enough {
            return None;
        }
        if ready && let Some(at) = dam_to_break(s, from) {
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
            return ready
                .then(|| self.target(s, from))
                .flatten()
                .filter(clear)
                .map(|t| (t, format!("{what} with {} regiments", army.len())));
        };
        if !clear(&t) {
            return None;
        }
        let needed = ODDS_NEEDED + ODDS_CAUTION * persona.caution();
        // A push goes unless the odds are hopeless.
        let go = ready && (margin >= needed || full || pushing && margin >= PUSH_ODDS)
            || enough && margin >= ODDS_STRIKE;
        go.then(|| {
            (
                t,
                format!("{what} with {} regiments: odds {margin:+.2}", army.len()),
            )
        })
    }

    /// The enemy building to attack with the best odds: for each enemy it
    /// knows a building of, the nearest such building, scored by how a
    /// fight against the army defending it would go, less a little for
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
                let theirs = spymaster::defenders(s, o, at);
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

    /// At the target: every regiment goes for one of the nearest enemy
    /// buildings, towers first, spread over the few nearest.
    /// On a raid, main buildings next.
    fn knock_down(&mut self, s: &Sense, going: &[&Seen], at: Vec2, raiding: bool) {
        let rest = self.siege_works(s, going, at);
        let going = &rest[..];
        let mut targets = spymaster::enemy_sighted(s);
        // Come to break a dam: its tiles over the river and nothing else.
        let water = |t: &Sighted| t.role == Role::Dam && s.terrain.water(t.at);
        let breaking = targets.iter().any(|t| water(t) && t.at.distance(at) <= 1.5);
        // Walls and barricades in the way are knocked down too; a bridge is
        // anyone's to cross, stakes are walked through, and a dam is
        // broken only on purpose.
        targets.retain(|t| {
            t.at.distance(at) <= AT_TARGET * 2.0
                && if breaking {
                    water(t)
                } else {
                    !matches!(t.role, Role::Bridge | Role::Stakes | Role::Dam)
                }
        });
        if targets.is_empty() {
            return;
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
        targets.truncate(3);
        // No climbers among fewer than CLIMBERS_SHARE regiments.
        let held = if going.len() >= CLIMBERS_SHARE {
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

    /// Against enemies near home, send up to [`WALL_MEN`] archers (or foot
    /// where it has none) onto its raised walls nearest them, and keep
    /// them there while the enemies stay; when they go, the men come down
    /// with the rest of the army's orders.
    fn man_walls(&mut self, s: &Sense, army: &[&Seen], home: Option<Vec2>) {
        let threat = match (self.goal, home) {
            (Goal::Defend(at), Some(home)) if at.distance(home) <= MAN_HOME => at,
            _ => {
                self.manning.clear();
                return;
            }
        };
        // Men whose tile has fallen, who broke, or who never got up are
        // let go (the last kept off walls till the fight ends).
        let late = s.now.saturating_sub(WALL_GRACE * gc_sim::TICKS_PER_SECOND);
        let structures = s.world.structures();
        let mut dropped = Vec::new();
        self.manning.retain(|&(h, tile, since)| {
            let keep = army.iter().any(|r| r.handle == h && !r.broken())
                && structures.is_some_and(|st| st.get(tile).is_some())
                && (since > late || s.world.on_wall(h));
            if !keep && since <= late && !s.world.on_wall(h) {
                dropped.push(h);
            }
            keep
        });
        self.off_walls.extend(dropped);
        if self.manning.len() < WALL_MEN {
            self.find_wall_men(s, army, threat);
        }
        for &(regiment, tile, _) in &self.manning {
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
        let late = s.now.saturating_sub(WALL_GRACE * gc_sim::TICKS_PER_SECOND);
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
        let fortified: Vec<Sighted> = (spymaster::enemy_structures(s, false).into_iter())
            .filter(|t| matches!(t.role, Role::Wall | Role::Defence))
            .collect();
        let near = |p: Vec2| -> Vec<&Sighted> {
            (fortified.iter())
                .filter(|t| t.at.distance(p) <= WORKS_REACH)
                .collect()
        };
        let ours = |p: Option<PlayerId>| p.is_some_and(|p| !s.view.rival(s.party, p));
        let mut ahead: Vec<_> = (s.world.holdings().iter())
            .filter(|h| !ours(h.holder))
            .collect();
        ahead.sort_by_key(|h| (h.last, h.act));
        let works = std::iter::once(at)
            .chain(ahead.iter().map(|h| v2(h.at)))
            .map(near)
            .find(|w| !w.is_empty())
            .unwrap_or_default();
        if works.is_empty() {
            return going.to_vec();
        }
        let manned = enemy_walls_held(s);
        let nearest = |from: Vec2, keep: &dyn Fn(&Sighted) -> bool| {
            (works.iter().copied())
                .filter(|t| keep(t))
                .min_by(|a, b| a.at.distance(from).total_cmp(&b.at.distance(from)))
        };
        let mut rest = Vec::with_capacity(going.len());
        let mut docked = Vec::new();
        let escorts: Vec<Vec2> = (going.iter())
            .filter(|r| !siege_engine(s, r))
            .map(|r| r.pos)
            .collect();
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
                        let may =
                            |t: &Sighted| t.seen && s.world.climb_check(r.handle, t.handle).is_ok();
                        let held = |t: &Sighted| manned.iter().any(|m| m.1 == t.handle) && may(t);
                        let unseen = |t: &Sighted| !t.seen && t.role == Role::Wall;
                        nearest(r.pos, &held)
                            .or_else(|| nearest(r.pos, &may))
                            .or_else(|| nearest(r.pos, &unseen))
                    }
                },
                Some(Engine::Ram) => nearest(r.pos, &|t| t.gate)
                    .or_else(|| nearest(r.pos, &|t| t.role == Role::Wall))
                    .or_else(|| nearest(r.pos, &|_| true)),
                Some(Engine::Breaker) => nearest(r.pos, &|t| t.role == Role::Defence)
                    .or_else(|| nearest(r.pos, &|t| t.role == Role::Wall)),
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
                        group: 0,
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

    /// Whether regiment `h` is one it keeps on its walls.
    fn mans(&self, h: RegimentHandle) -> bool {
        self.manning.iter().any(|m| m.0 == h)
    }

    /// Send more of `army` onto its raised walls nearest `threat`, up to
    /// [`WALL_MEN`].
    fn find_wall_men(&mut self, s: &Sense, army: &[&Seen], threat: Vec2) {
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

    /// Stand on the Heart: the few nearest it close round its middle, the
    /// rest in a ring further out facing away from it.
    fn hold_heart(&mut self, s: &Sense, going: &[&Seen], at: Vec2) {
        let rest = self.siege_works(s, going, at);
        let going = &rest[..];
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
        let n = going.len();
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
                priority: 2,
                group: 0,
            });
        }
    }
}

/// The supply in fighters it waits for before setting out: a wave that
/// grows with the game and shrinks with aggression.
fn usual_wave(s: &Sense, persona: &Personality) -> f32 {
    let minutes = s.now as f32 / (60.0 * TICKS_PER_SECOND as f32);
    let boldness = 1.3 - 0.6 * persona.aggression();
    ((FIRST_WAVE + PER_MINUTE * minutes) * boldness).min(BIGGEST_WAVE)
}

/// Whether its supply is used up to within a regiment or so of its cap:
/// waiting for a bigger army gains nothing.
fn capped(s: &Sense) -> bool {
    s.world
        .bank(s.party)
        .is_some_and(|b| b.supply_used + CAP_SLACK >= b.supply_cap.clamp(1, supply_ceiling(s, b)))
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
fn supply_ceiling(s: &Sense, b: gc_sim::economy::Bank) -> u32 {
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

/// The ground the army goes to hold: the Titan's Heart, or in a Siege
/// (docs/48) the holding it fights for now. An attacker goes for the
/// first holding its side doesn't hold, act by act (the last objective
/// last); a defender goes to take back what the attackers hold, the last
/// objective first, then the holding nearest it in the story.
fn ground(s: &Sense) -> Option<gc_sim::verdict::HeartView> {
    let Some(siege) = s.world.siege_view() else {
        return s.world.heart();
    };
    let ours = |p: Option<gc_sim::PlayerId>| p.is_some_and(|p| !s.view.rival(s.party, p));
    let attacker = siege.attacks(s.party);
    let holdings = s.world.holdings();
    let pick = if attacker {
        // Holding the last objective, it stays there till it has won.
        (holdings.iter().find(|h| h.last && ours(h.holder))).or_else(|| {
            (holdings.iter())
                .filter(|h| !ours(h.holder))
                .min_by_key(|h| (h.last, h.act))
        })
    } else {
        (holdings.iter())
            .filter(|h| h.holder.is_some() && !ours(h.holder))
            .max_by_key(|h| (h.last, h.act))
    }?;
    Some(gc_sim::verdict::HeartView {
        at: pick.at,
        unlock: 0,
        open: true,
        held: pick.holder.map(|p| (p, pick.since)),
    })
}

/// Who holds the Heart: `Some(true)` an enemy, `Some(false)` its own side
/// or a friend, `None` nobody.
fn heart_held_by_enemy(s: &Sense) -> Option<bool> {
    heart_holder(s).map(|(enemy, _)| enemy)
}

/// Whether an enemy holds the Heart, and the tick it took it.
fn heart_holder(s: &Sense) -> Option<(bool, u32)> {
    let (p, since) = ground(s)?.held?;
    Some((s.view.rival(s.party, p), since))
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
fn heart_alarm(s: &Sense, holder: Option<(bool, u32)>) -> bool {
    holder.is_some_and(|(enemy, since)| enemy && s.world.tick_count() >= since + HEART_ALARM)
}

/// Whether an enemy has held the Heart a while (see [`heart_alarm`]) and
/// it knows of no other enemy: nobody else will stop them.
fn lone_alarm(s: &Sense, holder: Option<(bool, u32)>) -> bool {
    heart_alarm(s, holder) && spymaster::enemies(s).len() < 2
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

/// The middle of the enemies it sees at its buildings, if they are a
/// threat worth the whole army: at a main building, or a good part of the
/// army's strength. A few passing by an outlying building are left to the
/// buildings and the regiments at the rally point.
fn threat_to_home(s: &Sense, army: &[&Seen], home: Option<Vec2>) -> Option<(Vec2, bool)> {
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
    let serious = theirs as f32 >= share * ours as f32;
    (!near.is_empty() && serious).then(|| (centroid(&near), at_home))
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
                priority: ROUTINE,
                group: brigade_group(brigade),
            });
        }
    }
}

fn centroid(rs: &[&Seen]) -> Vec2 {
    crate::captain::helpers::centroid(rs)
}

fn centroid_of(view: &Perception, hs: &[RegimentHandle]) -> Option<Vec2> {
    let rs: Vec<&Seen> = hs.iter().filter_map(|h| view.get(*h)).collect();
    (!rs.is_empty()).then(|| centroid(&rs))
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
