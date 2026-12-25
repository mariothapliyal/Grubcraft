//! The Conquest layers of a mind (docs/18-ai.md, "Inside a mind"): the
//! [`Steward`](steward::Steward) runs the economy, production and building;
//! the [`Marshal`](marshal::Marshal) runs the army and hands each battle to
//! a [`Captain`](crate::Captain). The [`spymaster`] says what it believes
//! of each enemy's army, its level's [`Strategy`] how it plays the long
//! game, and its [`opening`] how it spends its first minutes.
//!
//! A Conquest mind plays by the same rules as any other: it reads what its
//! side sees (fog of war), and acts only through the commands a player's
//! clicks would send, with its level's reaction time and attention.

mod beat;
pub mod calls;
pub mod creeper;
mod crossings;
mod floodland;
pub mod fordwatch;
pub mod kit;
mod loads;
pub mod marshal;
mod menders;
mod moats;
pub mod opening;
pub mod pace;
mod pilgrim;
pub mod placing;
pub mod raider;
mod saboteurs;
pub mod scout;
pub mod sovereign;
pub mod spymaster;
pub mod steward;
mod storm;
pub mod strategy;
#[cfg(test)]
pub(crate) mod testbed;
mod walls;
mod wallwatch;
mod withdraw;

use std::sync::Arc;

use gc_sim::{Command, PlayerCommand, PlayerId, RegimentHandle, World};
use glam::Vec2;

use crate::cost::{Planner, timed};
use crate::difficulty::Knobs;
use crate::orders::{Act, Hands, Want};
use crate::perception::Perception;
use crate::terrain::Terrain;
use beat::Beat;
use kit::Kit;
use marshal::Marshal;
use opening::Opening;
use sovereign::Sovereign;
use steward::Steward;
use strategy::Strategy;

/// The share of its orders a minute (percent) that goes on the economy;
/// the army has the rest.
const ECONOMY_SHARE: u32 = 40;

/// What the Conquest layers read at each look.
pub struct Sense<'a> {
    pub world: &'a World,
    /// What its side sees.
    pub view: &'a Perception,
    pub kit: &'a Kit,
    pub party: PlayerId,
    pub now: u32,
    /// Its level's reaction time, in ticks.
    pub reaction: u32,
    pub terrain: &'a Terrain,
    /// The tick from which it expands once its seeps are full.
    pub expand_after: u32,
    /// How its level plays the long game, with its opening's early rules
    /// while that lasts.
    pub plan: Strategy,
    /// The enemy its Sovereign goes for first.
    pub focus: Option<u8>,
    /// When its Sovereign's next timing push sets out.
    pub push: Option<u32>,
    /// Its personality's caution, 0 to 1: how early and how much it
    /// fortifies.
    pub caution: f32,
    /// What it does with the rivers (see [`crate::river`]).
    pub river: crate::river::RiverUse,
    /// Casts its heroes' abilities where and when they do most.
    pub casts_well: bool,
}

impl Sense<'_> {
    /// Where its side has eyes on the land: its regiments, and the middles
    /// of its buildings (who sees a flood set off, `crate::river`).
    pub fn eyes(&self) -> impl Iterator<Item = glam::Vec2> + '_ {
        let regiments = (self.view.regiments.iter())
            .filter(|r| r.owner == self.party)
            .map(|r| r.pos);
        let buildings = (self.world.structures().into_iter())
            .flat_map(gc_sim::Structures::iter)
            .filter(|v| v.owner == self.party)
            .map(|v| crate::perception::v2(v.centre()));
        regiments.chain(buildings)
    }

    /// [`Sense::eyes`] while they matter to what it knows of the rivers:
    /// for a flood nobody has been told of, and only for a General or
    /// Warlord (see `crate::river::front_seen`). None otherwise.
    pub fn river_eyes(&self) -> Vec<glam::Vec2> {
        let mut fronts = self.world.flood().rivers().fronts();
        if self.river >= crate::river::RiverUse::Uses && fronts.any(|f| !crate::river::told(f)) {
            self.eyes().collect()
        } else {
            Vec::new()
        }
    }

    /// Whether its side attacks in a Siege.
    pub fn besieging(&self) -> bool {
        self.world
            .siege_view()
            .is_some_and(|v| v.attacks(self.party))
    }

    /// Whether it defends in a Siege.
    pub fn defending(&self) -> bool {
        self.world
            .siege_view()
            .is_some_and(|v| v.defends(self.party))
    }

    /// Where its Sovereign's timing push stands now.
    pub fn push_phase(&self) -> sovereign::PushPhase {
        sovereign::push_phase(self.push, self.now)
    }

    /// An order for `regiment` to walk to `to` (or the nearest ground it
    /// can stand on), for a party out on its own.
    fn walk(&self, regiment: RegimentHandle, to: Vec2, priority: u8, group: u32) -> Want {
        self.go(regiment, to, false, priority, group)
    }

    /// [`Sense::walk`], fighting whatever it meets on the way (`hunt`).
    fn go(&self, regiment: RegimentHandle, to: Vec2, hunt: bool, priority: u8, group: u32) -> Want {
        let to = self
            .terrain
            .nearest_walkable(to, 6.0)
            .unwrap_or_else(|| self.terrain.clamp(to, 2.0));
        Want {
            regiment,
            act: Act::Move {
                to,
                facing: None,
                pace: 0.0,
                hunt,
            },
            priority,
            group,
        }
    }

    /// The pace of the slowest of a party's regiments `rs`, tiles a
    /// second, kept sensible for working out how long a trip takes.
    fn slowest<'a>(&self, rs: impl Iterator<Item = &'a crate::perception::Seen>) -> f32 {
        rs.map(|r| self.view.pace(r))
            .fold(f32::MAX, f32::min)
            .clamp(0.5, 50.0)
    }
}

/// What regiment `r` weighs on the ground, as the sim counts it (see
/// [`gc_sim::nav::Load`]): siege engines and artillery most, then heavy
/// cavalry and monsters.
fn march_load(s: &Sense, r: &crate::perception::Seen) -> gc_sim::nav::Load {
    use gc_sim::nav::Load;
    use gc_sim::structures::Breaker;
    let unit = spymaster::unit_of(s, r);
    if s.view.unit(r).stats.mass != gc_sim::Mass::Heavy {
        Load::Foot
    } else if unit.is_some_and(|u| {
        u.engine.is_some() || matches!(u.breaker, Breaker::Siege | Breaker::Artillery)
    }) {
        Load::Engine
    } else {
        Load::Heavy
    }
}

/// A start further than this from home, tiles, is someone else's.
const OTHER_START: f32 = 30.0;

/// The nearest start to `home` that is someone else's: where the nearest
/// enemy comes from (the rally point and the works face it).
fn nearest_other_start(s: &Sense, home: Vec2) -> Option<Vec2> {
    other_starts(s, home).min_by(|a, b| a.distance(home).total_cmp(&b.distance(home)))
}

/// The starts on the map that are someone else's.
fn other_starts<'a>(s: &'a Sense, home: Vec2) -> impl Iterator<Item = Vec2> + 'a {
    s.kit
        .starts
        .iter()
        .copied()
        .filter(move |p| p.distance(home) > OTHER_START)
}

/// The posts of the creep camps not yet cleared: nothing is built near
/// them, and a lone regiment goes round them.
fn guarded_posts(s: &Sense) -> Vec<Vec2> {
    (s.view.camps().iter())
        .filter(|c| c.mood != gc_sim::camps::Mood::Cleared)
        .map(|c| crate::perception::v2(c.at))
        .collect()
}

/// A Conquest mind's economy and army.
pub struct Realm {
    kit: Arc<Kit>,
    pub steward: Steward,
    pub marshal: Marshal,
    pub sovereign: Sovereign,
    clicks: Hands,
    /// The tick from which it expands once its seeps are full.
    expand_after: u32,
    plan: Strategy,
    opening: &'static Opening,
    /// What it has made of its enemies' early builds.
    reads: Vec<spymaster::Scouted>,
    read_beat: Beat,
    /// Since when it has had no regiment and no coin for a worker (see
    /// [`Realm::hopeless`]), and whether it has conceded (the sim hears of
    /// it a few ticks later on a network).
    hopeless_since: Option<u32>,
    conceded: bool,
}

/// Ticks between its looks at its enemies' builds.
const READ_TICKS: u32 = 2 * gc_sim::TICKS_PER_SECOND;
/// Whether `bank` holds `(grub, marrow)`.
pub(crate) fn covers(bank: gc_sim::Bank, (grub, marrow): (u32, u32)) -> bool {
    bank.grub >= grub && bank.marrow >= marrow
}

/// How long it goes with nothing left (no regiment, no coin for a worker)
/// before it concedes: long enough for anything training to come out.
const HOPELESS_TICKS: u32 = 90 * gc_sim::TICKS_PER_SECOND;

impl Realm {
    /// Whether regiments of `unit` fight (not workers or traders).
    pub fn fights(&self, unit: gc_sim::UnitId) -> bool {
        (self.kit.unit(unit)).is_none_or(|u| !u.unit.worker && !u.unit.trades())
    }

    pub fn new(
        kit: Arc<Kit>,
        party: PlayerId,
        plan: Strategy,
        opening: &'static Opening,
        knobs: &Knobs,
        expand_after: u32,
    ) -> Realm {
        // One budget of orders a minute, split between the army and the
        // economy as a player splits their attention.
        let opm = knobs.orders_per_minute;
        let economy = opm * ECONOMY_SHARE / 100;
        Realm {
            kit,
            steward: Steward::new(),
            marshal: Marshal::new(party, knobs.reaction_ticks, opm - economy),
            sovereign: Sovereign::default(),
            clicks: Hands::new(party, knobs.reaction_ticks, economy, 3.0),
            expand_after,
            plan,
            opening,
            reads: Vec::new(),
            read_beat: Beat::default(),
            hopeless_since: None,
            conceded: false,
        }
    }

    /// `party`'s player takes their side back (see [`crate::Mind::hand_back`]).
    pub fn hand_back(&self, party: PlayerId, out: &mut Vec<PlayerCommand>) {
        self.steward.unlock(party, out);
    }

    /// Change how it plays the long game (for the arena, to measure one
    /// habit against a commander without it).
    pub fn change_plan(&mut self, change: impl FnOnce(&mut Strategy)) {
        change(&mut self.plan);
    }

    /// The enemy build it answers at tick `now`, while it does.
    fn answering(&self, now: u32) -> Option<spymaster::Scouted> {
        if !self.plan.adapts || now >= strategy::ANSWER_UNTIL {
            return None;
        }
        spymaster::to_answer(&self.reads)
    }

    /// The opening it plays, while it lasts at tick `now`.
    fn opening_at(&self, now: u32) -> Option<&'static Opening> {
        (now < self.opening.ends()).then_some(self.opening)
    }

    /// Economy orders sent so far.
    pub fn clicks(&self) -> &Hands {
        &self.clicks
    }

    /// An ally asks something of it (see [`calls`]).
    pub fn hear(&mut self, call: calls::Call) {
        self.marshal.calls.hear(call);
    }

    /// What it has told its allies since this was last asked.
    pub fn words(&mut self) -> Vec<calls::Word> {
        self.marshal.calls.words()
    }

    /// Look and append the orders due now to `out`.
    pub fn tick(
        &mut self,
        world: &World,
        mut captain: crate::captain::Ctx,
        out: &mut Vec<PlayerCommand>,
    ) {
        let kit = Arc::clone(&self.kit);
        if self.hopeless(world, captain.party, captain.view, captain.journal, out) {
            return;
        }
        let mut sense = Sense {
            world,
            view: captain.view,
            kit: &kit,
            party: captain.party,
            now: captain.view.tick,
            reaction: captain.knobs.reaction_ticks,
            terrain: captain.terrain,
            expand_after: self.expand_after,
            plan: self.plan.opening(self.opening_at(captain.view.tick)),
            focus: None,
            push: None,
            caution: captain.persona.caution(),
            river: captain.knobs.river,
            casts_well: captain.knobs.casts_well,
        };
        // A level that adapts reads its enemies' early builds and answers
        // the most pressing.
        if self.plan.adapts && self.read_beat.due(sense.party, sense.now, READ_TICKS) {
            self.read_beat.done(sense.now, READ_TICKS);
            let read = timed(Planner::Goals, || {
                spymaster::read_builds(&sense, &mut self.reads)
            });
            for r in read {
                captain.journal.note(
                    sense.now,
                    format!(
                        "Scouted {}: {}; answering with {}",
                        enemy_name(&self.marshal.belief, r.owner),
                        r.read.name(),
                        r.read.answer_name()
                    ),
                );
            }
        }
        // Answered from the tick it was read, so an answer's own early
        // expansion is due from then, not from every tick anew.
        if let Some(a) = self.answering(sense.now) {
            sense.plan = sense.plan.answer(Some(a.read), a.at);
        }
        let belief = &self.marshal.belief;
        let notes = timed(Planner::Goals, || {
            self.sovereign
                .think(&sense, captain.persona, |o| enemy_name(belief, o))
        });
        for note in notes {
            captain.journal.note(sense.now, note);
        }
        sense.focus = self.sovereign.focus.map(|(o, _)| o);
        sense.push = self.sovereign.push;
        self.clicks.refresh(sense.now);
        // The building its army marches on, for a forward Reliquary.
        let front = match self.marshal.goal {
            marshal::Goal::Attack(at) => Some(at),
            _ => None,
        };
        let note = timed(Planner::Economy, || {
            let army = self.marshal.errand();
            (self.steward).think(&sense, &mut self.clicks, self.marshal.rally, front, &army)
        });
        if let Some(note) = note {
            captain.journal.note(sense.now, note);
        }
        self.clicks.release(sense.now, out);
        let home = self.steward.home;
        timed(Planner::Army, || {
            self.marshal.tick(&mut captain, &sense, home, out);
        });
    }

    /// Whether it has given up: with no regiment left, not even a worker,
    /// and not the coin for a worker (nor any Tithe), for [`HOPELESS_TICKS`] on end, it
    /// concedes rather than stand idle to the end of the match.
    fn hopeless(
        &mut self,
        world: &World,
        party: PlayerId,
        view: &Perception,
        journal: &mut crate::journal::Journal,
        out: &mut Vec<PlayerCommand>,
    ) -> bool {
        if self.conceded || world.has_conceded(party) {
            return true;
        }
        let now = view.tick;
        let broke = || match (world.bank(party), self.kit.worker()) {
            // Tithe still raises troops (the Concord's contracts).
            (Some(b), Some(w)) => {
                b.tithe == 0 && !covers(b, (w.unit.cost_grub.into(), w.unit.cost_marrow.into()))
            }
            _ => false,
        };
        let none = || !view.regiments.iter().any(|r| r.owner == party);
        if world.verdict().is_some() || world.is_out(party) || !none() || !broke() {
            self.hopeless_since = None;
            return false;
        }
        let since = *self.hopeless_since.get_or_insert(now);
        if now < since + HOPELESS_TICKS {
            return false;
        }
        self.conceded = true;
        journal.note(
            now,
            "Nothing left to fight or work with: conceding".to_string(),
        );
        out.push(PlayerCommand {
            player: party,
            command: Command::Concede,
        });
        true
    }

    /// One line on what it is doing.
    pub fn summary(&self) -> String {
        let l = &self.steward.ledger;
        let fight = match self.marshal.captain() {
            Some(c) => format!(
                ", in battle ({}, {}{})",
                c.doctrine.name(),
                c.posture.name(),
                if c.finishing { ", finishing" } else { "" }
            ),
            None => String::new(),
        };
        let at = (self.marshal.goal.place())
            .map_or(String::new(), |p| format!(" at ({:.0}, {:.0})", p.x, p.y));
        format!(
            "tier {}, {}/{} workers, {} producing, army {}{at}{fight}",
            l.tier,
            l.workers,
            l.want_workers,
            l.producers,
            self.marshal.goal.name()
        )
    }

    /// The panel lines for the AI lens, from what it has already decided
    /// (nothing here reads the field or changes a decision): its economy,
    /// what it believes of each enemy's army, and what the army waits for.
    pub fn lens_lines(&self, now: u32) -> Vec<String> {
        let line = |label: &str, text: String| format!("  {label:<7} {text}");
        let saving = match self.steward.ledger.saving {
            (0, 0) => "nothing".to_string(),
            (g, 0) => format!("{g} Grub"),
            (0, m) => format!("{m} Marrow"),
            (g, m) => format!("{g} Grub, {m} Marrow"),
        };
        let producers = self.plan.producers_per_tier;
        let arming = if self.steward.arming() {
            "short of an army"
        } else {
            "army is enough for now"
        };
        let opening = if now < self.opening.ends() {
            format!(
                "opens with {} until {}",
                self.opening.name,
                crate::lens::clock(self.opening.ends())
            )
        } else {
            format!("opened with {}", self.opening.name)
        };
        let answer = self.answering(now).map_or(String::new(), |a| {
            format!(
                "; answering {}'s {}",
                enemy_name(&self.marshal.belief, a.owner),
                a.read.name()
            )
        });
        let mut lines = vec![line(
            "economy",
            format!(
                "{opening}{answer}; keeps {}% workers, {producers} producer{} a tier   saving: {saving}   arming: {arming}",
                self.plan.workers_percent,
                if producers == 1 { "" } else { "s" }
            ),
        )];
        let beliefs = &self.marshal.belief;
        let known: Vec<String> = beliefs
            .iter()
            .map(|b| {
                let odds = self
                    .marshal
                    .odds
                    .iter()
                    .find(|(o, ..)| *o == b.owner)
                    .map_or(String::new(), |&(_, o, at)| {
                        format!(", odds {o:+.2} as of {}", crate::lens::clock(at))
                    });
                format!("{} {} supply{odds}", enemy_name(beliefs, b.owner), b.supply)
            })
            .collect();
        lines.push(line(
            "belief",
            if known.is_empty() {
                "no enemy army seen yet".to_string()
            } else {
                known.join("; ")
            },
        ));
        if let Some(note) = self.marshal.plan_note(now, self.sovereign.push) {
            lines.push(line("plan", note));
        }
        let mut aims = Vec::new();
        if let Some((o, why)) = self.sovereign.focus {
            let name = enemy_name(&self.marshal.belief, o);
            aims.push(match why {
                sovereign::Why::Leader => format!("going for {name} first: they lead"),
                sovereign::Why::Grudge => format!("going for {name} first: they attacked us"),
            });
        }
        if let Some(t) = self.sovereign.push {
            aims.push(format!("timing push at {}", crate::lens::clock(t)));
        }
        if !aims.is_empty() {
            lines.push(line("aims", aims.join("; ")));
        }
        lines.push(line("scout", self.marshal.scout.note(now)));
        if self.plan.raids {
            let note = self
                .marshal
                .raider
                .note(now, |o| enemy_name(&self.marshal.belief, o));
            lines.push(line("raid", note));
        }
        if self.plan.creeps {
            lines.push(line("creeps", self.marshal.creeper.note()));
        }
        lines
    }
}

/// An enemy by its faction if it knows it, with its player's number when
/// two enemies share a faction, else by its seat.
fn enemy_name(beliefs: &[spymaster::Belief], owner: u8) -> String {
    let faction = beliefs
        .iter()
        .find(|b| b.owner == owner)
        .and_then(|b| b.faction);
    match faction {
        Some(f) if beliefs.iter().filter(|b| b.faction == faction).count() == 1 => {
            f.name().to_string()
        }
        Some(f) => format!("{} (player {})", f.name(), owner + 1),
        None => format!("player {}", owner + 1),
    }
}
