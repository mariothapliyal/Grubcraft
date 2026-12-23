//! Using the river against an enemy (docs/39-water-engine.md, section 5,
//! "What the computer players do"; stage 5): a General or Warlord tips
//! rafts, and the Clans fell bank woods, into the river above an enemy
//! bridge it has seen, so the debris strikes or jams it; timed, when a
//! flood is coming down, to ride the crest in, where it strikes hardest.
//! A Warlord also tips them at an enemy army wading a ford below.
//!
//! It is held to a few pieces a minute and a few afloat at once, and to a
//! tenth of what it has earned of late, so it never starves the army.
//!
//! Its other half keeps its own bridges up against all this: a bridge an
//! enemy's debris is drifting down on, or that debris has jammed against
//! lately, is braced (raised a level) as soon as it can be paid for, ahead
//! of other works (see [`Steward::brace_bridge`]).

use gc_sim::rivers::Band;
use gc_sim::rivers::debris::{DUMP_SECONDS, RAFT_GRUB};
use gc_sim::structures::{GROWN, Role, StructureHandle};
use gc_sim::{Command, PlayerId, RegimentHandle, TICKS_PER_SECOND};
use glam::Vec2;

use super::engineer::{tile_mid, tile_of};
use super::{Look, Steward, THINK_TICKS};
use crate::conquest::Sense;
use crate::orders::Hands as Clicks;
use crate::perception::v2;
use crate::river::RiverUse;

/// How often it looks for a place to tip debris in.
const LOOK_EVERY: u32 = 10 * TICKS_PER_SECOND;
/// How far above its target (tiles down the river) it tips debris in.
const NEAREST: u16 = 8;
const FURTHEST: u16 = 48;
/// How far round a target it looks for river bank to tip from, tiles.
const SEARCH: i32 = 40;
/// It looks along the banks every this many tiles.
const STEP: i32 = 2;
/// Seen enemy fighters this near a spot keep its workers away, tiles.
const GUARDED: f32 = 22.0;
/// An enemy tower this near a spot keeps its workers away, tiles.
const TOWER_REACH: f32 = 12.0;
/// The furthest a worker is sent to tip debris in, tiles.
const WALK_MOST: f32 = 80.0;
/// A seen enemy army this big wading a ford is worth rafts (Warlord).
pub(super) const ARMY_REGIMENTS: usize = 4;
/// The share of what it earned over [`EARNED_OVER`] it may spend on
/// rafts, percent, and that span.
const SPEND_PERCENT: u32 = 10;
const EARNED_OVER: u32 = 120 * TICKS_PER_SECOND;
/// Grub kept back whatever the rafts.
const KEPT: u32 = 40;
/// How near a crest's arrival its raft must arrive, seconds: a General
/// roughly, a Warlord closely.
const TIMING_GENERAL: u32 = 10;
const TIMING_WARLORD: u32 = 4;
/// How long debris jamming against one of its bridges marks it as
/// threatened, ticks.
const JAMMED_LATELY: u32 = 180 * TICKS_PER_SECOND;
/// Grub it keeps beyond the price of bracing a threatened bridge (the
/// works' usual reserve is set aside: a bridge about to go comes first).
const BRACE_SPARE: u32 = 40;
/// A felled patch of bank woods, tiles each way.
const FELL_SIDE: u8 = 3;

/// What it is doing with the river.
#[derive(Clone, Debug, Default)]
pub(super) struct Riverwork {
    next_look: u32,
    /// When it tipped or felled debris in lately (one entry a piece).
    pieces: Vec<u32>,
    /// What it spent on rafts lately, and when.
    spent: Vec<(u32, u32)>,
    /// The workers on their way to tip a raft in, and when each was sent.
    rafts: Vec<(RegimentHandle, u32)>,
    /// Its Grub at its last think, and what it gained since, by tick.
    banked: Option<u32>,
    earned: Vec<(u32, u32)>,
    /// When debris last jammed against each of its bridge tiles.
    jammed: Vec<(StructureHandle, u32)>,
    /// When it last braced each bridge tile: once a threat.
    braced: Vec<(StructureHandle, u32)>,
}

impl Riverwork {
    /// What it earned over [`EARNED_OVER`], Grub.
    fn earned_lately(&self) -> u32 {
        self.earned.iter().map(|e| e.1).sum()
    }
}

/// Where to tip debris in, and at what.
struct Spot {
    /// The river tile on the bank.
    at: (i32, i32),
    /// What it is for: a bridge (its pier's river tile) or an army in a
    /// ford.
    target: Target,
    /// Seconds for it to drift there now.
    drift: u32,
}

#[derive(Clone, Copy)]
enum Target {
    Bridge { river_at: (i32, i32) },
    Army(Vec2),
}

impl Steward {
    /// The Grub it can look to earn in `ticks`, by what it earned of late.
    pub(super) fn earns(&self, ticks: u32) -> u32 {
        let earned = u64::from(self.riverwork.earned_lately());
        (earned * u64::from(ticks) / u64::from(EARNED_OVER)) as u32
    }

    /// What it keeps back for the rafts on their way in: each is paid for
    /// as it goes in, and comes to nothing with the Grub spent.
    pub(super) fn rafts_due(&self) -> u32 {
        self.riverwork.rafts.len() as u32 * RAFT_GRUB
    }

    /// Keep count of what it earns (every think), for the rafts' budget
    /// and the hire of companies.
    pub(super) fn count_earnings(&mut self, s: &Sense) {
        let Some(bank) = s.world.bank(s.party) else {
            return;
        };
        let w = &mut self.riverwork;
        if let Some(was) = w.banked
            && bank.grub > was
        {
            w.earned.push((s.now, bank.grub - was));
        }
        w.banked = Some(bank.grub);
        let since = s.now.saturating_sub(EARNED_OVER);
        w.earned.retain(|&(t, _)| t >= since);
        w.spent.retain(|&(t, _)| t >= since);
        w.pieces.retain(|&t| t + 60 * TICKS_PER_SECOND > s.now);
        w.rafts.retain(|&(h, t)| {
            s.now <= t + s.reaction + THINK_TICKS || s.world.clearing_of(h).is_some()
        });
        // Debris jammed against its bridges: they are threatened a while.
        for j in s.world.flood().rivers().jams() {
            if j.owner == s.party {
                match w.jammed.iter_mut().find(|e| e.0 == j.deck) {
                    Some(e) => e.1 = s.now,
                    None => w.jammed.push((j.deck, s.now)),
                }
            }
        }
        w.jammed.retain(|&(_, t)| t + JAMMED_LATELY > s.now);
    }

    /// Tip a raft (or fell bank woods) into the river above an enemy
    /// bridge, or a Warlord above an enemy army in a ford. What it did,
    /// for the journal.
    pub(super) fn work_the_river(
        &mut self,
        s: &Sense,
        clicks: &mut Clicks,
        look: &Look,
    ) -> Option<String> {
        if s.river < RiverUse::Uses || s.now < self.riverwork.next_look || !clicks.free() {
            return None;
        }
        self.riverwork.next_look = s.now + LOOK_EVERY;
        let rivers = s.world.flood().rivers();
        if !rivers.any() || self.arming {
            return None;
        }
        let (per_minute, afloat) = match s.river {
            RiverUse::Masters => (3, 10),
            _ => (1, 4),
        };
        let w = &self.riverwork;
        if w.pieces.len() >= per_minute || rivers.debris().owned(s.party) >= afloat {
            return None;
        }
        let worker = s.kit.worker()?;
        let fells = worker.unit.clearing.fells;
        let bank = s.world.bank(s.party)?;
        let spent: u32 = w.spent.iter().map(|e| e.1).sum();
        let budget = w.earned_lately() * SPEND_PERCENT / 100;
        let can_pay = bank.grub >= RAFT_GRUB + KEPT && spent + RAFT_GRUB <= budget;
        if !can_pay && !fells {
            return None;
        }
        let spot = self.raft_spot(s, look)?;
        // A flood coming down at the target: the raft goes in to arrive on
        // its crest, where it strikes hardest.
        let w_handle = self.builder_at(s, look, spot.at)?;
        let w_seen = s.view.get(w_handle);
        let walk = w_seen.map_or(0.0, |r| r.pos.distance(tile_mid(spot.at)));
        if walk > WALK_MOST {
            return None;
        }
        let pace = w_seen.map_or(1.0, |r| s.view.pace(r).max(0.5));
        let travel = (walk / pace) as u32 + DUMP_SECONDS + spot.drift;
        let crest = crest_at(s, &spot);
        let timed = if let Some(crest_in) = crest {
            let slack = match s.river {
                RiverUse::Masters => TIMING_WARLORD,
                _ => TIMING_GENERAL,
            };
            if crest_in > travel + slack {
                // Too soon: wait for its moment.
                self.riverwork.next_look = s.now + TICKS_PER_SECOND;
                return None;
            }
            crest_in + slack >= travel
        } else {
            false
        };
        let (x, y) = spot.at;
        // The Clans fell bank woods in (free, slower); the others, and a
        // Clans worker with no wood to hand, tip a raft.
        let fell_at = fells.then(|| fell_patch(s, x, y)).flatten();
        let order = match fell_at {
            Some((fx, fy)) => Command::Fell {
                regiment: w_handle,
                tile: (fx as i16, fy as i16),
                size: (FELL_SIDE, FELL_SIDE),
            },
            None if can_pay => Command::Dump {
                regiment: w_handle,
                tile: (x as i16, y as i16),
            },
            None => return None,
        };
        if !clicks.give(s.now, order) {
            return None;
        }
        self.sent.push((w_handle, s.now));
        let w = &mut self.riverwork;
        w.pieces.push(s.now);
        if fell_at.is_none() {
            w.spent.push((s.now, RAFT_GRUB));
            w.rafts.push((w_handle, s.now));
        }
        let what = match spot.target {
            Target::Bridge { .. } => "above their bridge",
            Target::Army(_) => "at their army in the ford below",
        };
        let deed = if fell_at.is_some() {
            "Felling the bank woods into the river"
        } else {
            "Tipping a raft into the river"
        };
        Some(match crest {
            Some(c) if timed => {
                format!("{deed} {what}, timed to ride the flood's crest in ({c} s)")
            }
            _ => format!("{deed} {what}"),
        })
    }

    /// The best bank to tip debris in from: above a seen enemy bridge
    /// (the weakest, lowest-braced first), or a Warlord's above an enemy
    /// army in a ford, safe from enemy fighters and towers, nearest home.
    fn raft_spot(&self, s: &Sense, look: &Look) -> Option<Spot> {
        let st = s.world.structures()?;
        let table = st.buildings();
        let hostile = |o: PlayerId| o != s.party && s.view.hostile(s.party, o);
        let role = |b: u16| table.get(usize::from(b)).map(|b| b.role);
        // Their bridges it has seen, and their towers.
        let bridges: Vec<_> = (st.iter())
            .filter(|v| hostile(v.owner) && v.seen_by(s.party) && v.finished())
            .filter(|v| role(v.building) == Some(Role::Bridge))
            .collect();
        let towers: Vec<Vec2> = (st.iter())
            .filter(|v| hostile(v.owner) && v.seen_by(s.party))
            .filter(|v| role(v.building) == Some(Role::Defence))
            .map(|v| v2(v.centre()))
            .collect();
        let foes: Vec<Vec2> = (s.view.regiments.iter())
            .filter(|r| hostile(r.owner) && !r.broken() && !s.kit.is_worker(r.unit))
            .map(|r| r.pos)
            .collect();
        let safe = |p: Vec2| {
            foes.iter().all(|f| f.distance(p) > GUARDED)
                && towers.iter().all(|t| t.distance(p) > TOWER_REACH)
        };
        // Its armies to aim at (a Warlord): four or more regiments in a
        // ford.
        let mut armies: Vec<Vec2> = Vec::new();
        if s.river >= RiverUse::Masters {
            let wading: Vec<Vec2> = (s.view.regiments.iter())
                .filter(|r| hostile(r.owner) && !r.broken() && s.terrain.water(r.pos))
                .map(|r| r.pos)
                .collect();
            for &p in &wading {
                let near = wading.iter().filter(|q| q.distance(p) < 10.0).count();
                if near >= ARMY_REGIMENTS && armies.iter().all(|a| a.distance(p) > 10.0) {
                    armies.push(p);
                }
            }
        }
        let home = self
            .home
            .or_else(|| look.mine.first().map(super::Mine::at))?;
        let terrain = s.world.terrain();
        let rivers = s.world.flood().rivers();
        // Its share of the river's debris used up: no raft goes in anywhere.
        if rivers.share_used(s.party) {
            return None;
        }
        let mut best: Option<(f32, Spot)> = None;
        let mut weigh = |spot: Spot, score: f32| {
            if best.as_ref().is_none_or(|b| score > b.0) {
                best = Some((score, spot));
            }
        };
        let mut looked: Vec<(i32, i32)> = Vec::new();
        let centres = (bridges.iter().map(|b| b.tile)).chain(armies.iter().map(|a| tile_of(*a)));
        for (cx, cy) in centres {
            // One search a neighbourhood: a drawn bridge's tiles lie close.
            if looked
                .iter()
                .any(|&(x, y)| (x - cx).abs() + (y - cy).abs() < 8)
            {
                continue;
            }
            looked.push((cx, cy));
            for y in (cy - SEARCH..=cy + SEARCH).step_by(STEP as usize) {
                for x in (cx - SEARCH..=cx + SEARCH).step_by(STEP as usize) {
                    if !rivers.bank_river(terrain, x, y) {
                        continue;
                    }
                    let at = tile_mid((x, y));
                    if !safe(at) {
                        continue;
                    }
                    let from_home = at.distance(home);
                    if let Some(d) = s.world.raft_drift(x, y, FURTHEST)
                        && d.tiles >= NEAREST
                        && hostile(d.owner)
                        && let Some(b) = bridges.iter().find(|b| b.handle == d.deck)
                    {
                        let hurt = 1.0 - b.hp as f32 / b.max_hp.max(1) as f32;
                        let score =
                            100.0 * hurt + 30.0 * f32::from(3 - d.level.min(3)) - from_home / 4.0;
                        let target = Target::Bridge { river_at: d.at };
                        let spot = Spot {
                            at: (x, y),
                            target,
                            drift: d.seconds,
                        };
                        weigh(spot, score);
                    }
                    for &a in &armies {
                        let hit = |tx: i32, ty: i32| tile_mid((tx, ty)).distance(a) < 3.0;
                        if let Some((tiles, secs)) = s.world.raft_drifts_onto(x, y, FURTHEST, hit)
                            && tiles >= NEAREST / 2
                        {
                            let spot = Spot {
                                at: (x, y),
                                target: Target::Army(a),
                                drift: secs,
                            };
                            // Soonest there: the army won't wait.
                            weigh(spot, 150.0 - secs as f32 - from_home / 8.0);
                        }
                    }
                }
            }
        }
        best.map(|b| b.1)
    }

    /// A threatened bridge of its own raised a level, ahead of other
    /// works, as soon as it can pay with [`BRACE_SPARE`] left over: one an
    /// enemy's debris is drifting down on, or debris has jammed against
    /// lately. The order and the worker sent.
    pub(super) fn brace_bridge(
        &mut self,
        s: &Sense,
        look: &Look,
    ) -> Option<(Command, Option<gc_sim::RegimentHandle>)> {
        if s.river < RiverUse::Times {
            return None;
        }
        let spare = s.world.bank(s.party)?.grub;
        let rivers = s.world.flood().rivers();
        if !rivers.any() {
            return None;
        }
        // Each tile once a threat: braced in the last while, it waits.
        self.riverwork
            .braced
            .retain(|&(_, t)| t + JAMMED_LATELY > s.now);
        let braced = &self.riverwork.braced;
        // Its bridge tiles it could raise now, before the drift is read.
        let raisable: Vec<_> = (look.mine.iter())
            .filter(|m| m.finished() && m.stats.role == Role::Bridge)
            .filter(|m| !braced.iter().any(|b| b.0 == m.view.handle))
            .filter_map(|m| {
                let r = s.world.wall_level(s.party, m.view.handle).ok()?;
                (r.afford && spare >= r.grub + BRACE_SPARE).then_some((m, r))
            })
            .collect();
        if raisable.is_empty() {
            return None;
        }
        let hostile = |o: u8| o != s.party && s.view.hostile(s.party, o);
        // Where their pieces afloat will fetch up.
        let mut threatened: Vec<StructureHandle> = (rivers.debris_seen())
            .filter(|p| !p.grounded && p.owner.is_some_and(hostile))
            .filter_map(|p| {
                let (x, y) = (p.at.x.floor_int(), p.at.y.floor_int());
                s.world.raft_drift(x, y, FURTHEST * 2)
            })
            .filter(|d| d.owner == s.party)
            .map(|d| d.deck)
            .collect();
        threatened.extend(self.riverwork.jammed.iter().map(|e| e.0));
        let (m, raise) = raisable
            .into_iter()
            .find(|(m, _)| threatened.contains(&m.view.handle))?;
        let grown = (s.kit.building(raise.to)).is_some_and(|b| b.stats.flags & GROWN != 0);
        let worker = self.hands(s, look, grown, m.view.tile)?;
        self.riverwork.braced.push((m.view.handle, s.now));
        Some((
            Command::RaiseWall {
                structure: m.view.handle,
                regiment: worker,
            },
            worker,
        ))
    }
}

/// Seconds till a flood's crest reaches the river at `spot`'s target, if
/// one its mind sees is coming (Flood band or more).
fn crest_at(s: &Sense, spot: &Spot) -> Option<u32> {
    let rivers = s.world.flood().rivers();
    let (x, y) = match spot.target {
        Target::Bridge { river_at, .. } => river_at,
        Target::Army(a) => tile_of(a),
    };
    let st = rivers.stretch_at(x, y)?;
    (rivers.fronts())
        .filter(|f| crate::river::front_seen(rivers, f, s.river, s.eyes()))
        .filter_map(|f| rivers.arriving(st, f))
        .filter(|c| Band::of(c.crest) >= Band::Flood)
        .map(|c| c.seconds)
        .min()
}

/// A patch of bank woods by river tile `(x, y)` to fell into it, as its
/// north-west tile, if there is one.
fn fell_patch(s: &Sense, x: i32, y: i32) -> Option<(i32, i32)> {
    let side = i32::from(FELL_SIDE);
    (-side..=1)
        .flat_map(|dy| (-side..=1).map(move |dx| (x + dx, y + dy)))
        .find(|&(fx, fy)| {
            let area = [fx, fy, side, side];
            s.world.clearable(area)
                && (fy..fy + side).any(|ty| (fx..fx + side).any(|tx| s.world.fells_into(tx, ty)))
        })
}
