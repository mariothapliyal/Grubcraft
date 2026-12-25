//! The Steward in a Siege (docs/48): the war chest pays every few seconds,
//! so nothing is gathered, traded or hired. It keeps a few workers to build
//! production and mend works, arms until its supply is full, and mends
//! walls, gates and towers the enemy has knocked about: its own, and as a
//! defender those of the side it holds the fortress with. As an attacker
//! it builds a siege ramp up a map's ramp site once its army holds the
//! foot.

use gc_sim::structures::{
    BuildingStats, GATE, LINE, NEEDS_POWER, POWERS_FIELD, Role, StructureHandle,
};
use gc_sim::{Command, PlayerId};

use glam::Vec2;

use super::{Clicks, Look, Steward, trains_fighters};
use crate::conquest::kit::KitBuilding;
use crate::conquest::{Sense, spymaster};
use crate::perception::v2;

/// Production buildings it keeps to spend the war chest, and the most it
/// adds while Grub piles up unspent, one for each so much of it.
pub(super) const PRODUCERS: usize = 5;
const PRODUCERS_MORE: usize = 4;
const PILED_UP: u32 = 2_500;
/// Workers it keeps: defenders more, to mend the fortress.
const ATTACKER_WORKERS: usize = 5;
const DEFENDER_WORKERS: usize = 9;
/// A work below this share of its hit points, percent, is mended.
const MEND_BELOW: u32 = 80;
/// At most this many workers mending at once.
const MENDERS: usize = 4;
/// Supply left free when it counts itself armed.
const ARMED_SLACK: u32 = 4;
/// Its army holds a ramp site's foot (docs/48, "The siege kit") with at
/// least this many fighting regiments within this many tiles of it, and
/// no enemy regiment as near as `RAMP_CLEAR`; then it lays a ramp there.
const RAMP_ARMY: usize = 3;
const RAMP_NEAR: f32 = 30.0;
const RAMP_CLEAR: f32 = 12.0;
/// Workers building a ramp at once (it goes up a tile at a time, and
/// several on it share the work).
const RAMP_BUILDERS: usize = 4;
/// Workers with this far to go to a ramp, in tiles, set out for it from one
/// place (no further apart than the second) this many together, or as many
/// as it is short of, or once they have waited this long: a tower on the
/// way shoots them one at a time, so it killed each that came alone and
/// few of those that came together.
const RAMP_FAR: f32 = 40.0;
const RAMP_TOGETHER: f32 = 24.0;
const RAMP_PARTY: usize = 3;
const PARTY_WAIT: u32 = 60 * gc_sim::TICKS_PER_SECOND;

/// A besieger's forward camp (docs/48, "Computer players"): once the
/// ground its army gathers at is this far from every main building of
/// its own, in tiles, it puts up a main building there (at a holding of
/// its own) and then this many production buildings within
/// `FORWARD_NEAR` of the ground, so that what it trains, and those coming
/// back to refill, have least far to walk. With no holding near, its camp
/// on the road ([`camp_on_the_way`]) gets the production alone. Not while
/// the enemy is stronger within `FORWARD_CLEAR` of the ground than its own
/// side is; each a little back from it towards home, off the holding's
/// yard.
const FORWARD_FAR: f32 = 64.0;
const FORWARD_PRODUCERS: usize = 2;
const FORWARD_NEAR: f32 = 24.0;
const FORWARD_CLEAR: f32 = 24.0;
const FORWARD_BACK: f32 = 10.0;
/// How many times the enemy's soldiers by a camp its side's there must be
/// for its builders to work under their guard.
const GUARDED: u32 = 2;
/// A camp on the road: this far short of the ground it fights for next,
/// in tiles (out of its works' reach, and a short march from them), and
/// further back a step at a time while that is no place for one.
const CAMP_OUT: f32 = 52.0;
const CAMP_STEP: f32 = 4.0;
/// How far from an enemy wall an army gathers, in tiles.
const WALL_CLEAR: f32 = 12.0;
/// Holdings this near where it gathers may have its camp, in tiles.
const CAMP_HOLDING: f32 = 40.0;
/// How far out of a tower's reach in clear air a building has to stand, in
/// tiles: a tower added to reaches a little further.
const TOWER_CLEAR: f32 = 4.0;

/// In a Siege, whether its side attacks.
pub(super) fn side(s: &Sense) -> Option<bool> {
    Some(s.world.siege_view()?.attacks(s.party))
}

/// The production buildings it wants with `grub` in hand.
pub(super) fn producers(grub: u32) -> usize {
    PRODUCERS + ((grub / PILED_UP) as usize).min(PRODUCERS_MORE)
}

pub(super) fn workers(attacker: bool) -> usize {
    if attacker {
        ATTACKER_WORKERS
    } else {
        DEFENDER_WORKERS
    }
}

/// Whether an enemy tower shoots as far as `p` or nearly, on a clear day
/// (fog and night shorten its reach for a while only): no place to put a
/// building up, since every worker sent dies at it. A besieger knows the
/// fortress it marches on, seen or not.
pub(super) fn under_towers(s: &Sense, p: Vec2) -> bool {
    s.world.structures().is_some_and(|st| {
        (st.iter().chain(st.missed(s.party))).any(|v| {
            s.view.rival(s.party, v.owner)
                && (st.buildings().get(usize::from(v.building)))
                    .and_then(|b| b.attack)
                    .is_some_and(|a| {
                        v2(v.centre()).distance(p) <= crate::perception::fx(a.range) + TOWER_CLEAR
                    })
        })
    })
}

/// Whether an army can gather at `p` out of the fortress's reach: clear of
/// its towers, and of the walls its men shoot from.
///
/// (On the big Conquest maps one of the first act's grounds lies on the
/// line of the bailey wall: nearest the next ground, it was where the army
/// gathered, under the wall, and it lost several armies there.)
pub(in crate::conquest) fn clear_of_works(s: &Sense, p: Vec2) -> bool {
    !under_towers(s, p) && !enemy_walls(s).any(|w| w.distance(p) <= WALL_CLEAR)
}

/// Where each piece of the enemy's walls and gates stands.
fn enemy_walls<'a>(s: &'a Sense) -> impl Iterator<Item = Vec2> + 'a {
    s.world.structures().into_iter().flat_map(move |st| {
        (st.iter().chain(st.missed(s.party)))
            .filter(|v| s.view.rival(s.party, v.owner))
            .filter(|v| {
                (st.buildings().get(usize::from(v.building)))
                    .is_some_and(|b| b.flags & (LINE | GATE) != 0)
            })
            .map(|v| v2(v.centre()))
    })
}

/// Where a besieger whose nearest ground, `held`, is a long march from the
/// ground it fights for next, `next`, makes its camp: on the road between
/// them, [`CAMP_OUT`] short of it and outside every wall across the road.
/// `None` when `held` is near enough to camp at, or nowhere between will
/// do.
///
/// (Without one it gathered, trained and refilled at the first ground it
/// took: on the big Conquest maps that is 160 tiles from the walls, so
/// most of its army was always on the road and it came at them a few
/// regiments at a time.)
pub(in crate::conquest) fn camp_on_the_way(s: &Sense, held: Vec2, next: Vec2) -> Option<Vec2> {
    let road = held.distance(next);
    let back = (held - next).normalize_or_zero();
    let land = s.terrain.ground_near(held)?;
    if CAMP_OUT + CAMP_HOLDING > road {
        return None;
    }
    let first = (enemy_walls(s).map(|w| w - next))
        .filter(|w| w.perp_dot(back).abs() <= WALL_CLEAR && w.dot(back) <= road)
        .map(|w| w.dot(back) + WALL_CLEAR)
        .fold(CAMP_OUT, f32::max);
    (0..)
        .map(|k| first + CAMP_STEP * k as f32)
        .take_while(|out| out + CAMP_HOLDING <= road)
        .map(|out| next + back * out)
        .find(|&p| s.terrain.walkable(p) && s.terrain.is_on(land, p) && !under_towers(s, p))
}

/// Whether builders can work at `at`: no enemy by it, or its side's army
/// there well the stronger.
fn guarded(s: &Sense, at: Vec2) -> bool {
    let near = |ours: bool| {
        (s.view.regiments.iter())
            .filter(|r| r.pos.distance(at) <= FORWARD_CLEAR && !r.broken())
            .filter(|r| match ours {
                true => !s.view.hostile(s.party, r.owner) && !s.kit.all_workers.contains(&r.unit),
                false => s.view.rival(s.party, r.owner),
            })
            .map(|r| u32::from(r.models))
            .sum::<u32>()
    };
    let foes = near(false);
    foes == 0 || near(true) >= GUARDED * foes
}

/// Whether it still has supply to arm with.
pub(super) fn arming(s: &Sense) -> bool {
    s.world
        .bank(s.party)
        .is_some_and(|b| b.supply_used + ARMED_SLACK < b.supply_cap)
}

impl Steward {
    /// What a besieger puts up at its forward camp next, near where (see
    /// [`FORWARD_FAR`]), and the camp's ground with how far from it the
    /// building may stand: `rally` is where its army gathers, by the
    /// holding nearest the ground it fights for next.
    pub(super) fn forward_camp<'k>(
        &self,
        s: &Sense<'k>,
        look: &Look,
        rally: Option<Vec2>,
    ) -> Option<(&'k KitBuilding, Vec2, (Vec2, f32))> {
        if side(s) != Some(true) || s.now < self.next_forward {
            return None;
        }
        let (rally, home) = (rally?, self.home?);
        // The ground it gathers by: holdings of its side's, the nearest
        // first, or with none near, its camp on the road.
        let mut camps: Vec<(Vec2, Option<PlayerId>)> = (s.world.holdings().iter())
            .filter(|h| h.kind.is_ground() && spymaster::friendly(s, h.holder))
            .map(|h| (v2(h.at), h.holder))
            .filter(|c| c.0.distance(rally) <= CAMP_HOLDING && clear_of_works(s, c.0))
            .collect();
        camps.sort_by(|a, b| a.0.distance(rally).total_cmp(&b.0.distance(rally)));
        if camps.is_empty() {
            camps.push((rally, None));
        }
        (camps.into_iter()).find_map(|(at, holder)| self.camp_building(s, look, home, at, holder))
    }

    /// What it puts up next at its camp at `at`, a holding `holder` holds
    /// or a place on the road, if it can now.
    fn camp_building<'k>(
        &self,
        s: &Sense<'k>,
        look: &Look,
        home: Vec2,
        at: Vec2,
        holder: Option<PlayerId>,
    ) -> Option<(&'k KitBuilding, Vec2, (Vec2, f32))> {
        // A main building already by the ground: its camp, unless that is
        // home, and the front still near enough home to need none.
        let hall = (look.mine.iter())
            .filter(|m| m.stats.role == Role::Main && m.at().distance(at) <= FORWARD_FAR)
            .min_by(|a, b| a.at().distance(at).total_cmp(&b.at().distance(at)));
        if hall.is_some_and(|m| m.at().distance(home) <= 1.0) || !guarded(s, at) {
            return None;
        }
        let near = || (look.mine.iter()).filter(|m| m.at().distance(at) <= FORWARD_NEAR);
        let pick = match hall {
            // A main building only at a holding of its own (an ally's
            // won't found a camp, nor will the road), and then production
            // once it stands; elsewhere production only.
            None if holder == Some(s.party) => s.kit.main().map(|b| (b, true)),
            Some(h) if !h.finished() => return None,
            _ => {
                let producers = near()
                    .filter(|m| m.stats.role != Role::Main && trains_fighters(s, m.view.building))
                    .count();
                let b = (producers < FORWARD_PRODUCERS)
                    .then(|| self.production_type(s, look))
                    .flatten()?;
                // The Choir's need a field of power to stand in first.
                if b.stats.flags & NEEDS_POWER == 0 {
                    Some((b, false))
                } else {
                    match near().find(|m| m.stats.flags & POWERS_FIELD != 0) {
                        Some(m) if !m.finished() => return None,
                        Some(_) => Some((b, false)),
                        None => (s.kit.buildings.iter())
                            .filter(|b| b.stats.flags & POWERS_FIELD != 0)
                            .filter(|b| b.stats.flags & NEEDS_POWER == 0)
                            .filter(|b| b.stats.role != Role::Main && b.stats.tier <= 1)
                            .min_by_key(|b| b.stats.cost_grub)
                            .map(|b| (b, false)),
                    }
                }
            }
        };
        let (b, main) = pick?;
        // Back towards home, or as near that way as is out of reach of the
        // towers left standing about the ground; with nowhere such, none
        // till they are down.
        let way = (home - at).normalize_or(Vec2::Y) * FORWARD_BACK;
        let back = [0.0, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0]
            .map(|turn: f32| at + Vec2::from_angle(turn.to_radians()).rotate(way))
            .into_iter()
            .find(|&p| !under_towers(s, p))?;
        // A main building must stand by the holding.
        let reach = if main {
            gc_sim::siege::FORWARD_CAMP_TILES as f32 - 1.0
        } else {
            FORWARD_NEAR
        };
        Some((b, back, (at, reach)))
    }

    /// Send free workers to mend damaged walls, gates and towers: its own,
    /// and a defender's allies' too (the defenders share their works).
    pub(super) fn mend_works(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(siege) = s.world.siege_view() else {
            return;
        };
        let Some(structures) = s.world.structures() else {
            return;
        };
        // A worker used up by what it starts can't mend.
        if s.kit.worker().is_none_or(|w| w.unit.consumed) {
            return;
        }
        let table = structures.buildings();
        let ours =
            |owner: PlayerId| owner == s.party || siege.defends(s.party) && siege.defends(owner);
        let mends_works = |b: u16| {
            table.get(usize::from(b)).is_some_and(|b| {
                b.flags & (LINE | GATE) != 0 || matches!(b.role, Role::Defence | Role::Main)
            })
        };
        // What its workers are building or mending now.
        let targets: Vec<StructureHandle> = (look.workers.iter())
            .filter_map(|w| s.world.building_target(w.handle))
            .collect();
        let mut menders = 0;
        let mut hurt = Vec::new();
        for v in structures
            .iter()
            .filter(|v| ours(v.owner) && v.built_percent >= 100)
        {
            let on_it = targets.iter().filter(|&&h| h == v.handle).count();
            menders += on_it;
            let knocked = u64::from(v.hp) * 100 < u64::from(v.max_hp) * u64::from(MEND_BELOW);
            if knocked && on_it == 0 && mends_works(v.building) && !self.mending(v.handle) {
                hurt.push(v);
            }
        }
        // The most knocked about first.
        hurt.sort_by_key(|v| u64::from(v.hp) * 1000 / u64::from(v.max_hp.max(1)));
        for v in hurt.into_iter().take(MENDERS.saturating_sub(menders)) {
            let Some(w) = self.builder(s, look, v2(v.centre())) else {
                return;
            };
            let order = Command::Construct {
                regiment: w,
                structure: v.handle,
            };
            if clicks.give(s.now, order) {
                // Not in `busy`, which reads an order on a finished
                // building as an upgrade.
                self.sent.push((w, s.now));
                self.mends.push((v.handle, s.now));
            }
        }
    }

    /// As an attacker, build a siege ramp: lay one at the ramp site whose
    /// foot its army holds (see [`RAMP_ARMY`]), the one with most of its
    /// fighters near, when no ramp of its side is going up and it can pay
    /// for the whole of it (a fallen ramp's site is laid again the same
    /// way); and keep [`RAMP_BUILDERS`] workers on its ramp going up.
    pub(super) fn build_ramps(&mut self, s: &Sense, clicks: &mut Clicks, look: &Look) {
        let Some(siege) = s.world.siege_view() else {
            return;
        };
        let sites = s.world.ramp_sites();
        if sites.is_empty() || !siege.attacks(s.party) {
            return;
        }
        let (Some(ramp), Some(structures)) = (s.kit.works(Role::Ramp), s.world.structures()) else {
            return;
        };
        // Its ramp going up: workers on its unfinished tile nearest a
        // site's foot (it is built from the foot up).
        let to_foot = |at: Vec2| {
            (sites.iter())
                .map(|r| v2(r.foot_point()).distance(at))
                .fold(f32::MAX, f32::min)
        };
        let ramps = || look.mine.iter().filter(|m| m.stats.is_ramp());
        let going_up = (ramps().filter(|m| !m.finished()))
            .map(|m| (to_foot(m.at()), m))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, m)) = going_up {
            let handles: Vec<StructureHandle> = ramps().map(|m| m.view.handle).collect();
            let on_ramps = (look.workers.iter())
                .filter_map(|w| s.world.building_target(w.handle))
                .filter(|h| handles.contains(h))
                .count();
            let short = RAMP_BUILDERS.saturating_sub(on_ramps);
            let mut party = false;
            for _ in 0..short {
                let Some(w) = self.builder(s, look, m.at()) else {
                    return;
                };
                let from = s.view.get(w).map_or(m.at(), |w| w.pos);
                if !party && from.distance(m.at()) > RAMP_FAR {
                    let with = (look.workers.iter())
                        .filter(|w| self.free(s, w) && w.pos.distance(from) <= RAMP_TOGETHER)
                        .count();
                    let since = *self.party_since.get_or_insert(s.now);
                    if with < RAMP_PARTY.min(short) && s.now < since + PARTY_WAIT {
                        return;
                    }
                    party = true;
                    self.party_since = None;
                }
                let order = Command::Construct {
                    regiment: w,
                    structure: m.view.handle,
                };
                if !clicks.give(s.now, order) {
                    return;
                }
                self.sent.push((w, s.now));
            }
            return;
        }
        self.party_since = None;
        // One ramp at a time for its side: none while an ally's goes up.
        let table = structures.buildings();
        let going_up = (structures.iter()).any(|v| {
            siege.attacks(v.owner)
                && !v.finished()
                && (table.get(usize::from(v.building))).is_some_and(BuildingStats::is_ramp)
        });
        if going_up {
            return;
        }
        let foe_near = |at: Vec2| {
            (s.view.regiments.iter())
                .any(|r| siege.defends(r.owner) && r.pos.distance(at) < RAMP_CLEAR)
        };
        // Held sites first (cheap), then the sim's own check of laying it
        // there now: room, price, and nothing in the way.
        let Some((site, _)) = (sites.iter())
            .filter_map(|site| {
                let foot = v2(site.foot_point());
                let near = (look.army.iter())
                    .filter(|r| r.pos.distance(foot) < RAMP_NEAR)
                    .count();
                (near >= RAMP_ARMY && !foe_near(foot)).then_some((site, near))
            })
            .filter(|(site, _)| {
                let (foot, top) = site.ends();
                (s.world.wall_plan(s.party, ramp.id, foot, top))
                    .is_ok_and(|plan| plan.iter().all(|t| t.fits.is_ok()))
            })
            .max_by_key(|&(_, near)| near)
        else {
            return;
        };
        let Some(w) = self.builder(s, look, v2(site.foot_point())) else {
            return;
        };
        let order = Command::BuildWall {
            regiment: Some(w),
            building: ramp.id,
            from: site.foot,
            to: site.top,
        };
        if clicks.give(s.now, order) {
            self.sent.push((w, s.now));
        }
    }

    /// As a defender, light a beacon its side holds once the attackers
    /// press: they hold ground of the Siege's, or are taking the beacon's.
    pub(super) fn light_beacons(&mut self, s: &Sense, clicks: &mut Clicks) {
        let Some(siege) = s.world.siege_view() else {
            return;
        };
        if !siege.defends(s.party) {
            return;
        }
        let holdings = s.world.holdings();
        let ground_lost = (holdings.iter())
            .any(|h| h.kind.is_ground() && h.holder.is_some_and(|p| siege.attacks(p)));
        let pressed = |at: usize| {
            ground_lost
                || (holdings.get(at).and_then(|h| h.taking)).is_some_and(|(p, _)| siege.attacks(p))
        };
        for (k, b) in s.world.siege_beacons().iter().enumerate() {
            if s.world.may_light(s.party, k) && pressed(usize::from(b.setup.holding)) {
                let order = Command::LightBeacon { beacon: k as u8 };
                clicks.give(s.now, order);
                return;
            }
        }
    }

    /// Whether a mending order to building `h` is still on its way.
    fn mending(&self, h: StructureHandle) -> bool {
        self.mends.iter().any(|m| m.0 == h)
    }
}
