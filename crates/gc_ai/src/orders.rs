//! From decisions to commands (docs/18-ai.md, "Commands and attention").
//!
//! The battle layers say what they want each regiment to do; this layer
//! decides what actually gets sent, the way a person's hands would:
//! - **No order spam.** A regiment's order is only replaced when the new
//!   one differs meaningfully, or when the old one plainly isn't being
//!   carried out (it stopped short, or wandered off chasing someone else).
//! - **Attention budget.** Orders cost attention, which refills at the
//!   difficulty's orders-per-minute rate. A line moving together is one
//!   order, like a right-drag. When attention runs short the most urgent
//!   orders go first and the rest wait for the next look.
//! - **Reaction time.** Every order leaves a fixed delay after it is decided,
//!   like a human's reaction (on top of the network's own input delay).

use std::collections::VecDeque;

use gc_sim::orders::Step;
use gc_sim::structures::StructureHandle;
use gc_sim::{Command, PlayerCommand, PlayerId, RegimentHandle, World};
use glam::Vec2;

use crate::perception::{Perception, Seen, to_fx, to_fx_vec, v2, vec_angle};
use crate::{hazards, stances};

/// What a regiment should do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// March to `to`, then face `facing` (or keep the direction of travel).
    /// `pace` is tiles per second; zero means the regiment's own speed.
    /// `hunt` makes it an attack-move: it stops to fight enemies met on the
    /// way, then marches on.
    Move {
        to: Vec2,
        facing: Option<Vec2>,
        pace: f32,
        hunt: bool,
    },
    /// Close with an enemy and fight it, or shoot it from range.
    Attack(RegimentHandle),
    /// Close with an enemy building and knock it down (Conquest).
    Siege(StructureHandle),
    /// Climb an enemy's raised wall tile on ladders and take it (Conquest).
    Climb(StructureHandle),
    /// Climb onto its own raised wall tile and hold the walkway (Conquest).
    Man(StructureHandle),
    /// Pull out of its fight in good order (see [`Command::FallBack`]):
    /// horse whose charge is spent, to run in again at full weight.
    FallBack,
}

impl Act {
    /// Where it takes the regiment, if anywhere: none for a fall back, or
    /// an enemy out of `view`.
    pub fn goal(&self, view: &Perception, world: &World) -> Option<Vec2> {
        match *self {
            Act::Move { to, .. } => Some(to),
            Act::Attack(h) => view.get(h).map(|r| r.pos),
            Act::Siege(h) | Act::Climb(h) | Act::Man(h) => {
                (world.structures()?.get(h)).map(|b| v2(b.centre()))
            }
            Act::FallBack => None,
        }
    }
}

/// A decision about one regiment.
#[derive(Clone, Copy, Debug)]
pub struct Want {
    pub regiment: RegimentHandle,
    pub act: Act,
    /// Higher goes first when attention is short.
    pub priority: u8,
    /// Orders in the same nonzero group are given together and cost one
    /// order between them.
    pub group: u32,
}

/// Moves to points closer than this to the last one sent aren't re-sent.
const MOVE_SLACK: f32 = 2.5;
/// Facings closer than this (cosine of about 10 degrees) count as the same.
const FACING_SLACK: f32 = 0.985;
/// A regiment at rest is sent on to a place moved at least this far from
/// the one it was sent to.
const SETTLE: f32 = 1.5;
/// A regiment within this many tiles of its destination has arrived.
pub(crate) const ARRIVED: f32 = 2.0;
/// Ticks after an order lands before checking it is being carried out.
const GRACE_TICKS: u32 = 20;
/// The group for orders to attack `target`, one per target (0 is no group
/// and 1 is the formation's moves).
pub fn attack_group(target: RegimentHandle) -> u32 {
    target.index.saturating_add(2)
}

/// The group for siege engines sent to knock down `target` together, one
/// per building.
pub fn siege_group(target: gc_sim::structures::StructureHandle) -> u32 {
    SIEGE_GROUPS.saturating_add(target.index)
}
const SIEGE_GROUPS: u32 = 0x0800_0000;

/// Orders at this priority or below are routine: they wait while attention
/// is short, keeping some in hand for urgent ones.
pub const ROUTINE: u8 = 1;
/// Ticks an order waits for attention before it goes ahead of the others of
/// its priority. (The first ones decided took all of it each look, so in a
/// long fight the last never went: a Siege's engines stood where they were
/// built for a quarter of an hour.)
const OVERDUE: u32 = 5 * gc_sim::TICKS_PER_SECOND;
/// How long after the look it was last wanted at an order still counts as
/// waiting: looks at the whole army come less often than a battle's.
const STILL_WANTED: u32 = 2 * gc_sim::TICKS_PER_SECOND;
/// The most orders' worth of attention left for those overdue that another
/// look decides (a battle looks more often than the army behind it, and
/// took all there was the moment there was any).
const SET_ASIDE: u8 = 2;
/// How many times a move that stops short is re-sent before giving up on it
/// (its destination may be somewhere it can't reach).
const RETRIES: u8 = 2;

#[derive(Clone, Copy, Debug)]
struct Sent {
    regiment: RegimentHandle,
    act: Act,
    /// Tick the order reaches the simulation.
    lands: u32,
    /// Distance to the destination or target at the last look after it landed.
    last_distance: Option<f32>,
    retries: u8,
}

/// An order waiting for attention.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    regiment: RegimentHandle,
    since: u32,
    /// The look it was last wanted at.
    seen: u32,
    priority: u8,
    group: u32,
}

impl Waiting {
    /// Whether it is still waiting, rather than long since dropped.
    fn wanted(&self, now: u32) -> bool {
        now <= self.seen + STILL_WANTED
    }

    fn overdue(&self, now: u32) -> bool {
        now >= self.since + OVERDUE && self.wanted(now)
    }
}

#[derive(Clone)]
pub struct Orders {
    hands: Hands,
    /// The order last decided for each regiment, by pool index.
    sent: Vec<Option<Sent>>,
    /// When each regiment was last told to brace, by pool index.
    bracing: Vec<Option<(RegimentHandle, u32)>>,
    /// Each regiment's order waiting for attention, by pool index (see
    /// [`OVERDUE`]).
    waiting: Vec<Option<Waiting>>,
    /// Groups already paid for in this look (a handful at most), kept to
    /// reuse its room.
    paid_groups: Vec<u32>,
    /// Orders decided so far, by priority, and how many were repeats of
    /// one not being carried out.
    pub decided: [u32; 8],
    /// Looks at which a wanted order had to wait for attention, by priority.
    pub waited: [u32; 8],
    pub repeats: u32,
    /// Attention spent so far.
    pub spent: u32,
}

impl Orders {
    pub fn new(party: PlayerId, reaction_ticks: u32, orders_per_minute: u32) -> Orders {
        Orders {
            hands: Hands::new(party, reaction_ticks, orders_per_minute, 3.0),
            sent: Vec::new(),
            bracing: Vec::new(),
            waiting: Vec::new(),
            paid_groups: Vec::new(),
            decided: [0; 8],
            waited: [0; 8],
            repeats: 0,
            spent: 0,
        }
    }

    /// Decide which of `wants` to send. Wants for regiments that are gone
    /// are ignored. Reorders `wants` by priority.
    pub fn decide(&mut self, view: &Perception, wants: &mut [Want]) {
        let now = view.tick;
        self.hands.refresh(now);
        // Most urgent first; among equals, those overdue, the longest
        // waiting first, then the order they were decided.
        let waiting = std::mem::take(&mut self.waiting);
        let overdue = |w: &Want| {
            (waiting.get(w.regiment.index as usize).copied().flatten())
                .filter(|x| x.regiment == w.regiment && x.overdue(now))
        };
        wants.sort_by_key(|w| {
            let since = overdue(w).map_or(u32::MAX, |x| x.since);
            (std::cmp::Reverse(w.priority), since)
        });
        // Those overdue that aren't among these.
        // (One of a group stands for all: they go on one order.)
        let mut others: Vec<Waiting> = Vec::new();
        for x in waiting.iter().flatten().filter(|x| x.overdue(now)) {
            if !wants.iter().any(|w| w.regiment == x.regiment) {
                match (others.iter_mut()).find(|o| o.group != 0 && o.group == x.group) {
                    Some(o) => o.since = o.since.min(x.since),
                    None => others.push(*x),
                }
            }
        }
        self.waiting = waiting;
        let mut paid_groups = std::mem::take(&mut self.paid_groups);
        paid_groups.clear();
        for w in wants.iter() {
            let i = w.regiment.index as usize;
            if self.sent.len() <= i {
                self.sent.resize(i + 1, None);
            }
            if self.waiting.len() <= i {
                self.waiting.resize(i + 1, None);
            }
            let waited =
                (self.waiting[i].take()).filter(|x| x.regiment == w.regiment && x.wanted(now));
            let Some(r) = view.get(w.regiment) else {
                continue;
            };
            let prev = self.sent[i].filter(|s| s.regiment == w.regiment);
            if already_there(r, &w.act) {
                continue;
            }
            // (Getting clear of fire, flood and the like comes first.)
            if w.priority < hazards::FLEE && self.set_against_horse(view, r) {
                continue;
            }
            let needed = match prev {
                None => true,
                Some(s) if !same(&s.act, &w.act) => true,
                Some(s) if now >= s.lands && moved_on(r, &s.act, &w.act) => true,
                Some(s) => self.not_carried_out(view, r, s),
            };
            if !needed {
                continue;
            }
            let free = w.group != 0 && paid_groups.contains(&w.group);
            if !free {
                // Routine orders leave some attention in hand for urgent ones.
                let keep = if w.priority <= ROUTINE {
                    self.hands.cap * 0.5
                } else {
                    0.0
                };
                // ...and any, some for those that have waited longer.
                let since = (waited.filter(|x| x.overdue(now))).map_or(u32::MAX, |x| x.since);
                let owed = (others
                    .iter()
                    .filter(|x| x.priority >= w.priority && x.since < since))
                .take(usize::from(SET_ASIDE))
                .count();
                let keep = keep + owed as f32;
                if self.hands.attention < (1.0 + keep).min(self.hands.cap) {
                    self.waited[(w.priority as usize).min(7)] += 1;
                    self.waiting[i] = Some(Waiting {
                        regiment: w.regiment,
                        since: waited.map_or(now, |x| x.since),
                        seen: now,
                        priority: w.priority,
                        group: w.group,
                    });
                    continue;
                }
                self.hands.attention -= 1.0;
                self.spent += 1;
                if w.group != 0 {
                    paid_groups.push(w.group);
                }
            }
            let retries = match prev {
                // Sending a regiment at rest on to its shifted place is a new
                // order, not another try at one it stopped short of.
                Some(s) if same(&s.act, &w.act) && !moved_on(r, &s.act, &w.act) => s.retries + 1,
                _ => 0,
            };
            self.decided[(w.priority as usize).min(7)] += 1;
            if retries > 0 {
                self.repeats += 1;
            }
            self.sent[i] = Some(Sent {
                regiment: w.regiment,
                act: w.act,
                lands: now + self.hands.reaction,
                last_distance: None,
                retries,
            });
            self.hands
                .push(now, command(w.regiment, &w.act, brigade_of(w.group)));
        }
        self.paid_groups = paid_groups;
    }

    /// Whether `r` has its points set against cavalry: any other order would
    /// lift them just as the charge arrives, so it waits until the horse has
    /// struck or gone, and a few seconds at least, as horse weaves on its
    /// way in.
    fn set_against_horse(&self, view: &Perception, r: &Seen) -> bool {
        let told = self.bracing.get(r.handle.index as usize).copied().flatten();
        // (In a fight already, its points still count against the next.)
        !r.engaged
            && told.is_some_and(|(h, at)| h == r.handle && view.tick < at + stances::BRACE_KEEP)
            || r.braced && stances::horse_coming(view, self.hands.party, r, stances::BRACE_WITHIN)
    }

    /// Whether the last order sent to `r` plainly isn't being carried out,
    /// so sending it again is worth an order. Also notes how far it has to go.
    fn not_carried_out(&mut self, view: &Perception, r: &crate::perception::Seen, s: Sent) -> bool {
        let now = view.tick;
        if now < s.lands + GRACE_TICKS || r.engaged || r.broken() {
            return false;
        }
        // On an attack-move the sim turns it aside to fight and back onto
        // its march: going the other way meanwhile is the order at work.
        // So is a skirmisher stepping back from melee (docs/05-combat.md,
        // "Skirmish"): it takes its order up again on the spot.
        if r.diverted || r.stepping_back {
            return false;
        }
        let i = r.handle.index as usize;
        let distance = match s.act {
            Act::Move { to, .. } => r.pos.distance(to),
            Act::Attack(t) => match view.get(t) {
                Some(t) => r.pos.distance(t.pos),
                None => return false,
            },
            // Buildings aren't in the look: the Marshal, which can tell, has
            // a stopped siege forgotten so it can be sent again.
            Act::Siege(_) | Act::Climb(_) | Act::Man(_) | Act::FallBack => return false,
        };
        let last = s.last_distance;
        if let Some(sent) = self.sent[i].as_mut() {
            sent.last_distance = Some(distance);
        }
        let stopped_short = match s.act {
            Act::Move { .. } => !r.moving && distance > ARRIVED,
            Act::Attack(t) => {
                let range = view.unit(r).range;
                let reach = view.get(t).map_or(0.0, |t| r.radius() + t.radius());
                !r.moving && distance > range.max(reach) + 2.0
            }
            Act::Siege(_) | Act::Climb(_) | Act::Man(_) | Act::FallBack => false,
        };
        let walking_away = last.is_some_and(|d| distance > d + 1.0);
        (stopped_short && s.retries < RETRIES) || walking_away
    }

    /// Give `command` now if there is attention for it, outside the
    /// look's wants (an order of its own, such as lighting torches); it
    /// leaves after the reaction time. Returns whether it was given.
    pub fn give(&mut self, now: u32, command: Command) -> bool {
        self.hands.refresh(now);
        self.hands.give(now, command)
    }

    /// `h` was just told to brace: its points stay down until the horse has
    /// struck or gone (see [`Orders::decide`]). Bracing drops the order it
    /// was on, so the next one counts as new.
    pub fn told_to_brace(&mut self, h: RegimentHandle, now: u32) {
        let i = h.index as usize;
        if self.bracing.len() <= i {
            self.bracing.resize(i + 1, None);
        }
        self.bracing[i] = Some((h, now));
        if let Some(sent) = self.sent.get_mut(i) {
            *sent = None;
        }
    }

    /// Send the orders whose reaction time is up.
    pub fn release(&mut self, tick: u32, out: &mut Vec<PlayerCommand>) {
        self.hands.release(tick, out);
    }

    /// Orders sent so far, for the journal and tests.
    pub fn count(&self) -> u32 {
        self.hands.count
    }

    /// Forget the order last sent to `h` once it has landed, so the same
    /// order can be sent again: for one the caller can tell has stopped
    /// that this can't (a siege; buildings aren't in the look).
    pub fn forget_landed(&mut self, h: RegimentHandle, now: u32) {
        if self.landed(h, now).is_some() {
            self.sent[h.index as usize] = None;
        }
    }

    /// The order last sent to `h`, once it has had time to land.
    pub fn landed(&self, h: RegimentHandle, now: u32) -> Option<Act> {
        let sent = (*self.sent.get(h.index as usize)?)?;
        (sent.regiment == h && now >= sent.lands + GRACE_TICKS).then_some(sent.act)
    }

    /// The order last decided for a regiment, if any.
    pub fn last(&self, h: RegimentHandle) -> Option<Act> {
        self.sent
            .get(h.index as usize)
            .copied()
            .flatten()
            .filter(|s| s.regiment == h)
            .map(|s| s.act)
    }

    /// Orders waiting out their reaction time.
    pub fn pending(&self) -> usize {
        self.hands.queue.len()
    }
}

/// A mind's hands: attention, refilled at its level's orders per minute
/// up to a few seconds' worth, and the orders it has given waiting out its
/// reaction time. The army's [`Orders`] and a Conquest mind's economy
/// clicks each have their own, as a player splits theirs between base and
/// battle.
#[derive(Clone, Debug)]
pub struct Hands {
    party: PlayerId,
    reaction: u32,
    /// Attention per tick and the most that can be saved up.
    refill: f32,
    cap: f32,
    attention: f32,
    last_tick: Option<u32>,
    /// Orders given but not yet sent, in the order they were given.
    queue: VecDeque<(u32, Command)>,
    /// Orders sent so far.
    pub count: u32,
}

impl Hands {
    /// Hands for `party` at `orders_per_minute`, saving up a quarter of a
    /// minute's attention but never less than `least_cap` orders.
    pub fn new(
        party: PlayerId,
        reaction_ticks: u32,
        orders_per_minute: u32,
        least_cap: f32,
    ) -> Hands {
        let per_minute = orders_per_minute.max(1) as f32;
        let cap = (per_minute / 4.0).max(least_cap);
        Hands {
            party,
            reaction: reaction_ticks,
            refill: per_minute / (60.0 * crate::perception::TICKS),
            cap,
            attention: cap,
            last_tick: None,
            queue: VecDeque::new(),
            count: 0,
        }
    }

    /// Top attention up for the time since the last look.
    pub fn refresh(&mut self, now: u32) {
        if let Some(last) = self.last_tick {
            let dt = now.saturating_sub(last) as f32;
            self.attention = (self.attention + dt * self.refill).min(self.cap);
        }
        self.last_tick = Some(now);
    }

    /// Whether there is attention for another order now.
    pub fn free(&self) -> bool {
        self.attention >= 1.0
    }

    /// Spend attention on `command` if there is some; it leaves after the
    /// reaction time. Returns whether it was given.
    pub fn give(&mut self, now: u32, command: Command) -> bool {
        if !self.free() {
            return false;
        }
        self.attention -= 1.0;
        self.push(now, command);
        true
    }

    /// Queue `command` to leave after the reaction time, without spending
    /// attention: one of several orders given in the same click.
    pub fn push(&mut self, now: u32, command: Command) {
        self.queue.push_back((now + self.reaction, command));
    }

    /// Send the orders whose reaction time is up.
    pub fn release(&mut self, tick: u32, out: &mut Vec<PlayerCommand>) {
        while let Some(&(at, command)) = self.queue.front() {
            if at > tick {
                break;
            }
            self.queue.pop_front();
            self.count += 1;
            out.push(PlayerCommand {
                player: self.party,
                command,
            });
        }
    }
}

/// A small change to a move that has already arrived: worth an order once
/// the regiment stands at rest, where on the march it would only be jitter.
fn moved_on(r: &crate::perception::Seen, before: &Act, now: &Act) -> bool {
    match (*before, *now) {
        (Act::Move { to: a, .. }, Act::Move { to: b, .. }) => {
            !r.moving && a.distance(b) >= SETTLE && r.pos.distance(b) >= SETTLE
        }
        _ => false,
    }
}

/// A move to where the regiment already stands, facing the right way.
fn already_there(r: &crate::perception::Seen, act: &Act) -> bool {
    match *act {
        Act::Move { to, facing, .. } => {
            !r.moving
                && r.pos.distance(to) < ARRIVED
                && facing.is_none_or(|f| f.dot(r.facing) > FACING_SLACK)
        }
        Act::Attack(_) | Act::Siege(_) | Act::Climb(_) | Act::Man(_) | Act::FallBack => false,
    }
}

fn same(a: &Act, b: &Act) -> bool {
    match (a, b) {
        (Act::Attack(x), Act::Attack(y)) => x == y,
        (Act::FallBack, Act::FallBack) => true,
        (Act::Siege(x), Act::Siege(y))
        | (Act::Climb(x), Act::Climb(y))
        | (Act::Man(x), Act::Man(y)) => x == y,
        (
            Act::Move {
                to: a,
                facing: fa,
                pace: pa,
                hunt: ha,
            },
            Act::Move {
                to: b,
                facing: fb,
                pace: pb,
                hunt: hb,
            },
        ) => {
            ha == hb
                && a.distance(*b) < MOVE_SLACK
                && (pa - pb).abs() < 0.2
                && match (fa, fb) {
                    (None, None) => true,
                    (Some(x), Some(y)) => x.dot(*y) > FACING_SLACK,
                    _ => false,
                }
        }
        _ => false,
    }
}

/// Group numbers from here are brigades (see [`brigade_group`]).
const BRIGADE_GROUPS: u32 = 0x4000_0000;

/// The group number for moves that are not only given together but march
/// as one body, brigade `n` of this player's (see [`gc_sim::brigades`]):
/// they set off together, keep their shape and arrive together. The same
/// `n` each time the same body is ordered, so an order sent again changes
/// nothing.
pub fn brigade_group(n: u8) -> u32 {
    BRIGADE_GROUPS + u32::from(n) + 1
}

/// The brigade number the moves of `group` carry: none unless it is a
/// [`brigade_group`]. A computer player's numbers lie above those a
/// person's own orders take.
fn brigade_of(group: u32) -> u16 {
    match group.checked_sub(BRIGADE_GROUPS) {
        Some(n @ 1..=256) => gc_sim::brigades::PLAYER_NUMBERS + n as u16,
        _ => 0,
    }
}

fn command(regiment: RegimentHandle, act: &Act, brigade: u16) -> Command {
    match *act {
        Act::Move {
            to,
            facing,
            pace,
            hunt,
        } => Command::of_step(
            regiment,
            Step::Move {
                target: to_fx_vec(to),
                facing: facing.map(vec_angle),
                files: 0,
                pace: to_fx(pace),
                hunt,
                brigade,
            },
            false,
        ),
        Act::Attack(target) => Command::Attack { regiment, target },
        Act::Siege(structure) => Command::AttackStructure {
            regiment,
            structure,
        },
        Act::Climb(structure) => Command::Climb {
            regiment,
            structure,
        },
        Act::Man(structure) => Command::ManWall {
            regiment,
            structure,
        },
        Act::FallBack => Command::FallBack { regiment },
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn each_target_has_its_own_attack_group() {
        let h = |index| RegimentHandle {
            index,
            generation: 0,
        };
        // Once they shared a group 62 slots apart, so one attack rode free
        // on another's order.
        assert_ne!(attack_group(h(3)), attack_group(h(65)));
        assert!(attack_group(h(0)) > 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long battle that wants more orders than there is attention for,
    /// and looks more often, doesn't keep the regiments behind it waiting
    /// for good.
    #[test]
    fn an_order_long_waited_for_goes_ahead() {
        const FIGHTING: usize = 20;
        const WAITING: usize = 4;
        let all: Vec<Seen> = (0..(FIGHTING + WAITING) as u32)
            .map(|i| Seen::stub(i, 10.0 * i as f32, 0.0))
            .collect();
        let mut orders = Orders::new(0, 0, 60);
        let mut battle_orders = 0;
        let minute = 60 * gc_sim::TICKS_PER_SECOND;
        for tick in (0..minute).step_by(4) {
            let view = Perception::stub(tick, all.clone());
            // The battle's regiments are wanted somewhere new at each look.
            let to = |r: &Seen, y: f32| Want {
                regiment: r.handle,
                act: Act::Move {
                    to: r.pos + Vec2::new(0.0, y),
                    facing: None,
                    pace: 1.0,
                    hunt: false,
                },
                priority: 2,
                group: 0,
            };
            let y = if tick % 8 == 0 { 40.0 } else { 80.0 };
            let mut battle: Vec<Want> = all[..FIGHTING].iter().map(|r| to(r, y)).collect();
            let before = orders.spent;
            orders.decide(&view, &mut battle);
            battle_orders += orders.spent - before;
            // The army behind it is looked at once a second.
            if tick % gc_sim::TICKS_PER_SECOND == 8 {
                let mut rest: Vec<Want> = all[FIGHTING..].iter().map(|r| to(r, 40.0)).collect();
                orders.decide(&view, &mut rest);
            }
        }
        for r in &all[FIGHTING..] {
            assert!(
                orders.sent[r.handle.index as usize].is_some(),
                "regiment {} never had its order",
                r.handle.index
            );
        }
        assert!(
            battle_orders > 30,
            "the battle had only {battle_orders} orders"
        );
    }
}
