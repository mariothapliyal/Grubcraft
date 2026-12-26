//! Training the army: how much, of what mix, and where it gathers.

use gc_sim::structures::StructureHandle;
use gc_sim::{BuildingId, Command, TICKS_PER_SECOND, UnitId};
use glam::Vec2;

use crate::conquest::kit::KitUnit;
use crate::conquest::steward::workers::Mine;
use crate::conquest::steward::{ARMED_SLACK, Look, PER_BREAKER, QUEUE, Steward, siegework};
use crate::conquest::{Sense, marshal, menders, sovereign, spymaster};
use crate::orders::Hands as Clicks;
use crate::perception::{Class, to_fx_vec};

/// Army make-up it aims for, by class: line, shock, ranged.
const MIX: [f32; 3] = [0.5, 0.2, 0.3];

/// With this much of its supply limit used it trains no more of a class
/// this far past its share, nor (but for the line) of a unit that is this
/// much of its army already.
const CHOOSY_FROM: f32 = 0.6;

const OVER_SHARE: f32 = 0.1;

const MOST_OF_A_KIND: f32 = 0.25;

/// How far a level that counters shifts its make-up towards the answer to
/// the enemy army it has seen: its share of each class moves this much of
/// the class it beats into it.
const COUNTER_SHIFT: f32 = 0.5;

const MAX_BREAKERS: usize = 3;

/// A Siege attacker's siege train, by piece (ram, siege tower,
/// wall-breaker): one piece per [`PER_PIECE`] fighters, at most this many
/// of each kind. Wall-breakers most: a tower its menders keep up falls
/// only to several shooting at once.
const SIEGE_TRAIN: [usize; 3] = [2, 1, 4];

const PER_PIECE: usize = 3;

/// The army a level that weighs the odds keeps up before it spends on
/// growth: this much supply a minute of game time, up to the floor.
const ARMY_PER_MINUTE: f32 = 4.0;

const ARMY_FLOOR: f32 = 40.0;

/// Odds against an enemy army it knows of that make it arm.
const OUTMATCHED: f32 = -0.1;

/// The supply of a small regiment: with leave for less, a level that paces
/// itself has nothing to arm with.
const LEVY_LEAST: u8 = 3;

/// Whether building type `b` trains any fighters.
pub(super) fn trains_fighters(s: &Sense, b: BuildingId) -> bool {
    s.kit.trained_at(s.world, b).any(|u| u.fighter)
}

/// The supply a besieger's siege train still needs, given the `pieces`
/// of each kind it has (see [`SIEGE_TRAIN`]): what it can train at `tier`.
fn train_room(s: &Sense, tier: u8, pieces: &[usize; 3]) -> u32 {
    (SIEGE_TRAIN.iter().zip(pieces).enumerate())
        .map(|(e, (&want, &have))| {
            let supply = (s.kit.units.iter())
                .filter(|u| u.fighter && u.unit.tier <= tier)
                .filter(|u| u.unit.engine.is_some_and(|k| k.index() == e))
                .map(|u| u32::from(u.unit.supply))
                .max()
                .unwrap_or(0);
            want.saturating_sub(have) as u32 * supply
        })
        .sum()
}

/// The army it has and has queued, in regiments.
#[derive(Default)]
struct Tally {
    /// Its fighters by class: line, shock, ranged.
    by_class: [usize; 3],
    /// Its siege engines and artillery.
    breakers: usize,
    /// A Siege's attacker brings a siege train of the kit's pieces, by
    /// kind: rams, towers, wall-breakers (docs/48, "The siege kit").
    pieces: [usize; 3],
    /// How many of each unit.
    kinds: Vec<(UnitId, usize)>,
}

impl Tally {
    fn count(&mut self, s: &Sense, u: UnitId) {
        let Some(k) = s.kit.unit(u).filter(|k| k.fighter) else {
            return;
        };
        if let Some(e) = k.unit.engine {
            self.pieces[e.index()] += 1;
        }
        if is_breaker(k) {
            self.breakers += 1;
        } else if let Some(class) = class_of(s, u) {
            self.by_class[class] += 1;
        }
        match self.kinds.iter_mut().find(|(kind, _)| *kind == u) {
            Some((_, n)) => *n += 1,
            None => self.kinds.push((u, 1)),
        }
    }

    /// Whether unit `u` is as much of the army as one kind should be:
    /// [`MOST_OF_A_KIND`], or a bit over the `share` its class leaves each
    /// of its kinds where that is more, else an army with one kind of
    /// archer to train stops short. (The line may be all of a kind.)
    fn too_many(&self, s: &Sense, u: UnitId, share: f32) -> bool {
        let have = (self.kinds.iter()).find(|k| k.0 == u).map_or(0, |k| k.1);
        class_of(s, u) != Some(class_slot(Class::Line))
            && have as f32
                >= MOST_OF_A_KIND.max(share + OVER_SHARE)
                    * self.by_class.iter().sum::<usize>() as f32
    }
}

/// The class slot of unit `u` (see [`class_slot`]).
pub(super) fn class_of(s: &Sense, u: UnitId) -> Option<usize> {
    (s.view.units.get(usize::from(u))).map(|info| class_slot(info.class))
}

/// How many kinds of fighter of class slot `k`, breakers aside, its
/// buildings train.
fn types_trained(s: &Sense, look: &Look, k: usize) -> usize {
    (s.kit.units.iter())
        .filter(|u| u.fighter && u.unit.tier <= look.tier && !is_breaker(u))
        .filter(|u| class_of(s, u.id) == Some(k))
        .filter(|u| {
            (look.mine.iter())
                .any(|m| m.finished() && s.world.trains(s.party, m.view.building, u.id))
        })
        .count()
}

/// A siege engine or artillery: what knocks buildings down.
pub(super) fn is_breaker(u: &KitUnit) -> bool {
    matches!(
        u.unit.breaker,
        gc_sim::structures::Breaker::Siege | gc_sim::structures::Breaker::Artillery
    )
}

pub(in crate::conquest) fn class_slot(c: Class) -> usize {
    match c {
        Class::Line => 0,
        Class::Shock => 1,
        Class::Ranged => 2,
    }
}

impl Steward {
    /// Regiments queued at building `h`, counting those ordered but not
    /// yet landed.
    pub(super) fn queued(&self, p: &gc_sim::production::Production, h: StructureHandle) -> usize {
        p.queue_of(h).len()
            + self
                .busy
                .iter()
                .filter(|b| b.0 == h && b.1.is_some())
                .count()
    }

    /// For a besieger, the supply of all it has ordered and queued that
    /// isn't under way yet (the bank counts only what is); 0 for others. It
    /// orders only what there is supply for past that: one waiting for
    /// supply holds up those behind it, and its workers train behind its
    /// siege kit, so at its cap with its workers dead it built nothing
    /// until enough of its army fell.
    pub(super) fn supply_waiting(&self, s: &Sense, look: &Look) -> u32 {
        let Some(p) = (s.world.production()).filter(|_| siegework::side(s) == Some(true)) else {
            return 0;
        };
        let queued = (look.mine.iter()).flat_map(|m| {
            let h = m.view.handle;
            (p.queue_of(h).iter().enumerate())
                .filter(move |&(k, _)| p.ticks_left(h, k).is_none())
                .map(|(_, &u)| u)
        });
        (queued.chain(self.busy.iter().filter_map(|b| b.1)))
            .filter_map(|u| s.kit.unit(u))
            .map(|k| u32::from(k.unit.supply))
            .sum()
    }

    /// Keep every production building training, towards [`MIX`].
    pub(super) fn train_army(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
        rally: Option<Vec2>,
    ) {
        let Some(p) = s.world.production() else {
            return;
        };
        let Some(mut bank) = s.world.bank(s.party) else {
            return;
        };
        // What it has and has queued.
        let mut tally = Tally::default();
        let besieger = siegework::side(s) == Some(true);
        // Its side's train: with no walls or towers left by any ground still
        // to take it trains no more pieces, and its supply goes on
        // fighters.
        let (most, per) = if besieger {
            let most = if spymaster::works_ahead(s) {
                SIEGE_TRAIN.iter().sum()
            } else {
                0
            };
            (most, PER_PIECE)
        } else {
            (MAX_BREAKERS, PER_BREAKER)
        };
        for r in &look.army {
            tally.count(s, r.unit);
        }
        // A besieger's allies' pieces are its side's train too: two
        // attackers each with a full train spent a fifth of the side's
        // supply on engines.
        if besieger {
            for r in (s.view.regiments.iter())
                .filter(|r| r.owner != s.party && spymaster::friendly(s, Some(r.owner)))
            {
                if let Some(e) = spymaster::unit_of(s, r).and_then(|u| u.engine) {
                    tally.pieces[e.index()] += 1;
                }
            }
        }
        for m in &look.mine {
            for &u in p.queue_of(m.view.handle) {
                tally.count(s, u);
            }
        }
        // And what it ordered that has yet to reach a queue (a piece
        // counted twice for a moment only holds the next one back).
        for &(_, u, _) in &self.busy {
            if let Some(u) = u.filter(|_| besieger) {
                tally.count(s, u);
            }
        }
        // The menders it has, has queued and has ordered.
        let mut tending = (s.view.regiments.iter())
            .filter(|r| r.owner == s.party && menders::is_mender(s, r.unit))
            .count()
            + (look.mine.iter())
                .flat_map(|m| p.queue_of(m.view.handle))
                .filter(|&&u| menders::is_mender(s, u))
                .count()
            + (self.busy.iter())
                .filter(|b| b.1.is_some_and(|u| menders::is_mender(s, u)))
                .count();
        bank.supply_used += self.supply_waiting(s, look) + self.company_supply(s);
        let (save_grub, save_marrow) = self.ledger.saving;
        let save_grub = save_grub + self.rafts_due();
        // Its make-up, of the classes its buildings train.
        let mut mix = self.mix(s);
        // With supply to spare a regiment of any kind beats none (and what
        // it holds back for could be a long time coming).
        let choosy =
            bank.supply_used as f32 >= CHOOSY_FROM * marshal::supply_ceiling(s, bank) as f32;
        let mut types = [1; 3];
        if choosy {
            for (k, share) in mix.iter_mut().enumerate() {
                types[k] = types_trained(s, look, k);
                if types[k] == 0 {
                    *share = 0.0;
                }
            }
        }
        let all: f32 = mix.iter().sum();
        let mix = mix.map(|w| w / all.max(0.01));
        // A besieger trains at the buildings nearest its front first (its
        // forward camp's), so what it trains has least far to walk.
        let mut mine: Vec<&Mine> = look.mine.iter().filter(|m| m.finished()).collect();
        if let Some(front) = rally.filter(|_| besieger) {
            mine.sort_by(|a, b| a.at().distance(front).total_cmp(&b.at().distance(front)));
        }
        // Anyone else at the one that trains what the army is shortest of:
        // under a level's pace the first to buy took all the leave there
        // was, and it was always the one with the cheapest soldiers.
        if !besieger {
            let total = (tally.by_class.iter().sum::<usize>()).max(1) as f32;
            let need = |m: &Mine| {
                (s.kit.units.iter())
                    .filter(|u| u.fighter && u.unit.tier <= look.tier && !is_breaker(u))
                    .filter(|u| s.world.trains(s.party, m.view.building, u.id))
                    .filter_map(|u| class_of(s, u.id))
                    .map(|k| mix[k] - tally.by_class[k] as f32 / total)
                    .fold(-1.0, f32::max)
            };
            mine.sort_by_cached_key(|m| std::cmp::Reverse((need(m) * 1000.0) as i32));
        }
        for m in mine {
            if self.queued(p, m.view.handle) >= QUEUE {
                continue;
            }
            // What the building trains: in a Siege an attacker's main
            // building trains its faction's siege kit too.
            let options: Vec<&KitUnit> = (s.kit.units.iter())
                .filter(|u| s.world.trains(s.party, m.view.building, u.id))
                .filter(|u| u.fighter && u.unit.tier <= look.tier)
                .collect();
            // A mender for every few fighters comes before the next of those.
            let fighters = tally.by_class.iter().sum::<usize>();
            let mender = if s.plan.weighs_odds && tending < menders::wanted(fighters) {
                (s.kit.units.iter())
                    .filter(|u| s.world.trains(s.party, m.view.building, u.id))
                    .find(|u| u.unit.tier <= look.tier && menders::is_mender(s, u.id))
            } else {
                None
            };
            if options.is_empty() && mender.is_none() {
                continue;
            }
            let fighters = fighters + tally.breakers;
            // A besieger's train is counted by its pieces: artillery it
            // fields besides (the Clans' cannon) breaks no gate.
            let have = if besieger {
                tally.pieces.iter().sum()
            } else {
                tally.breakers
            };
            let want_breaker = have < most && fighters >= per * (have + 1);
            let total = fighters.max(1) as f32;
            let deficit = |u: &&KitUnit| -> f32 {
                // A besieger's pieces: the kind furthest short of its
                // share of the train first, none past that share.
                if let Some(e) = u.unit.engine.filter(|_| besieger) {
                    let (have, want) = (tally.pieces[e.index()], SIEGE_TRAIN[e.index()]);
                    return if want_breaker && have < want {
                        1.0 + (want - have) as f32 / 10.0
                    } else {
                        -1.0
                    };
                }
                if is_breaker(u) {
                    return if want_breaker && !besieger { 1.0 } else { -1.0 };
                }
                let Some(k) = class_of(s, u.id) else {
                    return -1.0;
                };
                mix[k] - tally.by_class[k] as f32 / total
            };
            // The class it is shortest of first, the higher tier first
            // within a class; the first it can pay for (so Grub piling up
            // while Marrow runs short still buys regiments). A besieger
            // trains no piece past its share of the siege train.
            // Nor does anyone a breaker past the few an army needs, or
            // more of one class or kind than an army wants: a building
            // that trains only one thing filled armies with rams, rocket
            // carts or moths, whatever they were short of. (Rams hurt no
            // regiment, so they are never bought as cheap fighters.)
            let mut options = options;
            options.retain(|u| {
                if is_breaker(u) || besieger && u.unit.engine.is_some() {
                    deficit(u) > 0.0
                } else {
                    !choosy
                        || deficit(u) > -OVER_SHARE
                            && class_of(s, u.id)
                                .is_some_and(|k| !tally.too_many(s, u.id, mix[k] / types[k] as f32))
                }
            });
            options.sort_by(|a, b| {
                deficit(b)
                    .total_cmp(&deficit(a))
                    .then(b.unit.tier.cmp(&a.unit.tier))
            });
            // What is set aside is kept back only from what it costs: a
            // Grub-only regiment doesn't wait on Marrow saved for a tier.
            let paid = |u: &&KitUnit| {
                let (g, m) = (u32::from(u.unit.cost_grub), u32::from(u.unit.cost_marrow));
                (g == 0 || bank.grub >= g + save_grub) && (m == 0 || bank.marrow >= m + save_marrow)
            };
            // A mender waits for no saving: an army that stands is worth
            // more mended than the next tier a little sooner.
            let in_hand = |u: &&KitUnit| {
                bank.grub >= u.unit.cost_grub.into() && bank.marrow >= u.unit.cost_marrow.into()
            };
            let Some(unit) = mender
                .filter(in_hand)
                .or_else(|| options.into_iter().find(paid))
            else {
                continue;
            };
            let (g, mr) = (
                u32::from(unit.unit.cost_grub),
                u32::from(unit.unit.cost_marrow),
            );
            // A besieger keeps room in its supply for the pieces its train
            // is short of while it may train one (one for every few
            // fighters): with its supply full of fighters it could never
            // replace a lost ram, and its walls would never come down.
            let room = if besieger && want_breaker && unit.unit.engine.is_none() {
                train_room(s, look.tier, &tally.pieces)
            } else {
                0
            };
            if bank.supply_used + u32::from(unit.unit.supply) + room > bank.supply_cap {
                if room > 0 {
                    continue;
                }
                return;
            }
            // As big an army as its level fields for now.
            if !self.may_levy(s, unit.unit.supply) {
                return;
            }
            if s.world.can_train(s.party, m.view.handle, unit.id).is_err() {
                continue;
            }
            if !clicks.give(
                s.now,
                Command::Train {
                    structure: m.view.handle,
                    unit: unit.id,
                },
            ) {
                return;
            }
            self.leave.spend(unit.unit.supply.into());
            bank.grub -= g;
            bank.marrow -= mr;
            bank.supply_used += u32::from(unit.unit.supply);
            if mender.is_some_and(|u| u.id == unit.id) {
                tending += 1;
            }
            tally.count(s, unit.id);
            self.busy.push((m.view.handle, Some(unit.id), s.now));
        }
    }

    /// Whether its level's pace lets it train a regiment of `supply` now
    /// (see [`super::super::pace`]).
    fn may_levy(&self, s: &Sense, supply: u8) -> bool {
        s.plan.pace.levy.is_none() || self.leave.allows(supply.into())
    }

    /// Whether it must build up its army before anything else: for a level
    /// that weighs the odds, while its army is smaller than what an enemy
    /// could have by now, or would lose to an enemy army it knows of.
    pub(super) fn must_arm(&self, s: &Sense, look: &Look) -> bool {
        // (Nor is a level that has trained all its pace allows short of an
        // army: it grows meanwhile.)
        if !s.plan.weighs_odds || !self.may_levy(s, LEVY_LEAST) {
            return false;
        }
        // Before a timing push it arms for it.
        let pushing_soon = s.push_phase() == sovereign::PushPhase::Arming;
        // At the supply limit (a Siege's own cap) there is nothing more to
        // arm with.
        if s.world
            .bank(s.party)
            .is_some_and(|b| b.supply_used + ARMED_SLACK >= marshal::supply_ceiling(s, b))
        {
            return false;
        }
        if pushing_soon {
            return true;
        }
        let minutes = s.now as f32 / (60 * TICKS_PER_SECOND) as f32;
        let supply = s.kit.supply_of(look.army.iter().copied());
        if supply < (ARMY_PER_MINUTE * minutes).min(ARMY_FLOOR) {
            return true;
        }
        let ours = look.army.iter().copied();
        spymaster::enemies(s)
            .into_iter()
            .any(|o| spymaster::odds(s, ours.clone(), spymaster::army_of(s, o)) < OUTMATCHED)
    }

    /// The army make-up it aims for: [`MIX`], or for a level that
    /// counters, shifted towards what beats the enemy armies it has seen:
    /// spears and line against riders, riders against archers, archers
    /// against a line.
    pub(super) fn mix(&self, s: &Sense) -> [f32; 3] {
        if !s.plan.counters {
            return MIX;
        }
        let [line, shock, ranged] = spymaster::classes(s, spymaster::enemy_army(s));
        if line + shock + ranged == 0.0 {
            return MIX;
        }
        // What beats each of theirs: line beats shock, shock beats ranged,
        // ranged beats line.
        let want = [
            MIX[0] + COUNTER_SHIFT * shock,
            MIX[1] + COUNTER_SHIFT * ranged,
            MIX[2] + COUNTER_SHIFT * line,
        ];
        let all: f32 = want.iter().sum();
        want.map(|w| w / all)
    }

    /// Point every production building's rally at `at`.
    pub(super) fn rally(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look, at: Vec2) {
        self.rallied
            .retain(|(h, _)| look.mine.iter().any(|m| m.view.handle == *h));
        for m in look.mine.iter().filter(|m| m.finished()) {
            if !trains_fighters(s, m.view.building) {
                continue;
            }
            let k = self.rallied.iter().position(|(h, _)| *h == m.view.handle);
            if k.is_some_and(|k| self.rallied[k].1.distance(at) < 4.0) {
                continue;
            }
            if !clicks.give(
                s.now,
                Command::Rally {
                    structure: m.view.handle,
                    at: to_fx_vec(at),
                },
            ) {
                return;
            }
            match k {
                Some(k) => self.rallied[k].1 = at,
                None => self.rallied.push((m.view.handle, at)),
            }
        }
    }
}
