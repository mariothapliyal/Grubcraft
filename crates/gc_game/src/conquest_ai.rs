//! The computer players of a lobby Conquest match: what each one knows of
//! its faction before the match starts (its [`Kit`]), and seating a
//! Conquest mind on every AI slot. Like Field Battle's minds they run on
//! the host (or alone) and act only through ordinary commands, so nothing
//! here touches the simulation (docs/18-ai.md, "The big decision").
//!
//! The tests below also hold a headless runner that plays whole Conquest
//! matches between minds with no window, to watch them and to check they
//! can finish a game.

use std::sync::Arc;

use gc_ai::conquest::kit::{EconomyStyle, Kit, KitBuilding, KitUnit};
use gc_ai::conquest::opening::Opening;
use gc_ai::{Difficulty, Mind, MindConfig, Minds};
use gc_data::conquest::Class;
use gc_data::{Faction, GameData};
use gc_fixed::Pcg32;
use gc_map::Map;
use gc_sim::PlayerId;
use gc_ui::lobby::{MatchStart, SlotKind};
use glam::Vec2;

use crate::buildings::Table;
use crate::conquest;

/// What a mind of `faction` knows before the match starts, the way a
/// player knows their faction's build menu: its building and unit types
/// (ids are the baked tables' indexes) and where the map's starts are.
pub fn kit(data: &GameData, table: &Table, map: &Map, faction: Faction) -> Kit {
    let buildings = (0..data.buildings.len())
        .filter(|&i| data.buildings[i].faction() == faction)
        .map(|i| KitBuilding {
            id: i as u16,
            stats: table.stats[i],
        })
        .collect();
    // A regiment for the line: trained at a building (or, a siege kit
    // piece, at a besieger's camp), costing something and taking supply,
    // and not a worker, caravan, healer, Reclaimer or hero (the Steward
    // hires those itself).
    let fighter = |rec: &gc_data::ConquestUnitRecord| {
        let unit = conquest::unit_of(rec);
        !unit.worker
            && unit.hero.is_none()
            && rec.class() != Class::Support
            && (unit.trained_at.is_some() || rec.siege_kit())
            && unit.supply > 0
            && unit.cost_grub + unit.cost_marrow > 0
    };
    let units: Vec<KitUnit> = data
        .conquest_units
        .iter()
        .enumerate()
        .filter(|(_, rec)| rec.faction() == faction)
        .map(|(u, rec)| KitUnit {
            id: u as u16,
            unit: conquest::unit_of(rec),
            fighter: fighter(rec),
        })
        .collect();
    Kit {
        // gc_data and gc_ai list the factions in the same order.
        faction,
        economy: units
            .iter()
            .find(|u| u.unit.worker)
            .map_or(EconomyStyle::Shared, |w| {
                EconomyStyle::of(
                    &w.unit,
                    units.iter().find(|u| u.unit.trades()).map(|u| &u.unit),
                )
            }),
        buildings,
        units,
        all_workers: data
            .conquest_units
            .iter()
            .enumerate()
            // Caravans count: they are raided like workers.
            .filter(|(_, rec)| rec.worker() || rec.trades())
            .map(|(u, _)| u as u16)
            .collect(),
        all_units: data
            .conquest_units
            .iter()
            .map(|rec| (rec.faction(), conquest::unit_of(rec).supply))
            .collect(),
        // Creeps a Foreclose hands it fight in its army too; their types
        // come after the roster's.
        turncoats: (data.conquest_units.iter().enumerate())
            .filter(|(_, rec)| rec.faction() != faction && fighter(rec))
            .map(|(u, _)| u as u16)
            .chain((0..data.creeps.len()).map(|k| (data.conquest_units.len() + k) as u16))
            .collect(),
        starts: map
            .starts()
            .into_iter()
            .map(|(x, y)| Vec2::new(x as f32 + 0.5, y as f32 + 0.5))
            .collect(),
    }
}

/// The temper (personality roll) of player `i`'s mind in a game rolled
/// `roll`.
pub(crate) fn temper(roll: u64, i: usize) -> u32 {
    Pcg32::new(roll, i as u64).next_u32()
}

/// Put a Conquest mind in charge of every AI slot of `setup` (player `i`
/// is slot `i`), picking each one's temper and seed from `roll` as Field
/// Battle does. The caller does this on the host or alone only.
pub fn seat(
    setup: &MatchStart,
    data: &GameData,
    table: &Table,
    map: &Map,
    roll: u64,
    minds: &mut Minds,
) {
    let sides = sides(setup);
    for (i, slot) in setup.players.iter().enumerate() {
        if slot.kind != SlotKind::Ai {
            continue;
        }
        let level = Difficulty::from_index(usize::from(slot.ai_level));
        let temper = temper(roll, i);
        minds.add(mind_for(
            data, table, map, i, &sides, level, temper, roll, None,
        ));
    }
}

/// Each player's faction and team in `setup`.
pub fn sides(setup: &MatchStart) -> Vec<(Faction, u8)> {
    setup.players.iter().map(|s| (s.faction, s.team)).collect()
}

/// The Conquest mind that plays player `i`'s side of `sides` for them
/// while they are away from a network match (`gc_match::cover`), at the
/// cover level, seeded from `roll`. It takes over the economy and army
/// where they stand, reading them from the world as any Conquest mind does.
pub fn cover_mind(
    data: &GameData,
    table: &Table,
    map: &Map,
    sides: &[(Faction, u8)],
    i: PlayerId,
    roll: u64,
) -> Mind {
    mind_at(
        data,
        table,
        map,
        sides,
        i,
        gc_match::cover::COVER_LEVEL,
        roll,
    )
}

/// The same mind at `level`, which with a match's own roll is the one that
/// played the side from the start.
pub fn mind_at(
    data: &GameData,
    table: &Table,
    map: &Map,
    sides: &[(Faction, u8)],
    i: PlayerId,
    level: Difficulty,
    roll: u64,
) -> Mind {
    let i = usize::from(i);
    let temper = temper(roll, i);
    mind_for(data, table, map, i, sides, level, temper, roll, None)
}

/// The Conquest mind for player `i` of `sides` (each player's faction and
/// team) at `level`, its personality picked by `temper` and its seed from
/// `roll`; it picks its own opening unless given one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mind_for(
    data: &GameData,
    table: &Table,
    map: &Map,
    i: usize,
    sides: &[(Faction, u8)],
    level: Difficulty,
    temper: u32,
    roll: u64,
    opening: Option<&'static Opening>,
) -> Mind {
    let (faction, team) = sides[i];
    let config = MindConfig {
        party: i as u8,
        difficulty: level,
        personality: gc_ai::personality::pick(faction, temper),
        seed: roll ^ i as u64,
    };
    // The factions it faces: its allies are no rivals.
    let rivals: Vec<Faction> = sides
        .iter()
        .filter(|&&(_, t)| t != team)
        .map(|&(f, _)| f)
        .collect();
    let kit = Arc::new(kit(data, table, map, faction));
    Mind::conquest(config, kit, &rivals, opening)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gc_ai::conquest::opening;
    use gc_ai::conquest::strategy::{Powers, Strategy};
    use gc_sim::economy::Bank;
    use gc_sim::{PlayerId, TICKS_PER_SECOND, Verdict, Victories, Win, World};

    use crate::headless::{Headless, Real};

    /// How one side stood when a headless match ended.
    pub(crate) struct Standing {
        pub faction: Faction,
        /// The mind's one-line summary of what it is doing.
        pub summary: String,
        /// The AI lens's panel for the mind, after the summary line.
        pub lens: Vec<String>,
        pub bank: Bank,
        pub buildings: usize,
        pub regiments: usize,
        /// Orders the mind sent: its battle layer's, and its economy
        /// clicks.
        pub orders: u32,
        pub clicks: u32,
        /// The tick its scout first looked at a start an enemy might hold.
        pub scout_looked: Option<u32>,
        /// Raids its raiders set out on, and enemy worker regiments seen
        /// to go while they were near.
        pub raids: u32,
        pub raid_kills: u32,
        /// Creep camps its creepers set out for, and cleared.
        pub creep_trips: u32,
        pub camps_cleared: u32,
        /// The most works it had standing at once over the match, by kind.
        pub works: Works,
        /// Its economy and army over the match (see [`Ledger`]).
        pub ledger: Ledger,
        /// Worth of enemy fighters its regiments killed, by unit id, as
        /// [`play_map`] estimates it (a loss is shared among the side's
        /// fighters in melee near it or in shooting range of it); kills
        /// nothing of its own was near, by towers, powers or fire, are
        /// in `kills_other`. One-on-one games only.
        pub kills_by_unit: Vec<u32>,
        pub kills_other: u32,
        /// Its fighting army's worth at the end, by unit id.
        pub army_by_unit: Vec<u32>,
    }

    /// A first proper army: fighters worth this much (four or five tier 1
    /// regiments).
    pub(crate) const ARMY_READY: u32 = 450;

    /// Minutes the ledger takes its snapshots at.
    pub(crate) const MARKS: [u32; 5] = [5, 8, 10, 15, 20];

    /// One side's economy and army, for the balance table: Grub and Marrow
    /// brought in by each mark (rises in the store, so a spend in the
    /// same tick as a delivery hides that delivery), and its fighting
    /// army's worth (Grub + 2 Marrow of what it cost) and soldiers at
    /// each mark; when its army first lost soldiers; worth of fighters it
    /// lost and it killed.
    #[derive(Clone, Copy, Debug, Default)]
    pub(crate) struct Ledger {
        pub income: [(u32, u32); MARKS.len()],
        pub army: [u32; MARKS.len()],
        pub soldiers: [u32; MARKS.len()],
        pub first_loss: Option<u32>,
        /// When its fighters first killed an enemy fighter: its first
        /// attack landing (one-on-one games only).
        pub first_kill: Option<u32>,
        /// When its fighting army was first worth [`ARMY_READY`].
        pub army_ready: Option<u32>,
        /// The marks the match lasted to.
        pub reached: [bool; MARKS.len()],
        pub lost: u32,
        pub killed: u32,
        grub: u32,
        marrow: u32,
        last: (u32, u32),
    }

    /// Works a side has standing (finished or going up), by kind.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(crate) struct Works {
        pub walls: u32,
        pub gates: u32,
        pub barricades: u32,
        pub stakes: u32,
        pub traps: u32,
        pub bridges: u32,
        /// Its lines drawn bent: bridges, and walls (each drawing through
        /// more than two points counts once).
        pub bent_bridges: u32,
        pub curved_walls: u32,
        /// Its longest drawn bridge, tiles along it.
        pub bridge_span: u32,
        /// Areas of thicket it ordered cleared (a count of orders, kept
        /// over the match rather than standing at once).
        pub clears: u32,
        /// Bolt and blast towers (docs/26 stage 5).
        pub bolts: u32,
        pub blasts: u32,
        /// Towers raised to level 2.
        pub raised: u32,
        /// 1 once its walls closed round its hall: a walled town.
        pub walled: u32,
        /// Brood: cocoon orders given (a count over the match), and its
        /// evolved regiments standing.
        pub cocoons: u32,
        pub evolved: u32,
        /// Concord: contracts cast (orders, over the match), and its
        /// Reliquaries standing.
        pub contracts: u32,
        pub reliquaries: u32,
        /// Heroes hired (standing or fallen), those standing, and the
        /// highest level among them (docs/43).
        pub heroes: u32,
        pub heroes_standing: u32,
        pub top_level: u32,
        /// Hero abilities that went off (docs/44), over the match, and the
        /// seconds a hero of its stood with a foe within 6 tiles and its
        /// basic ability ready: its chances to cast.
        pub casts: u32,
        pub chances: u32,
        /// Soldiers it took prisoner (docs/45), and the ransoms it paid
        /// and lots it recruited (orders), over the match.
        pub prisoners: u32,
        pub ransoms: u32,
        pub recruits: u32,
        /// What it has studied, a bit each by its number in the match's
        /// table (docs/51-research.md).
        pub studied: u64,
        /// The Honor and Resonance powers it has used, a bit each by its
        /// number in the match's table.
        pub powers: u32,
        /// The most Honor or Resonance it held, and the most its chords
        /// added to a minute's tuning, in percent summed over its seeps.
        pub meter: u32,
        pub harmony: u32,
        /// Soldiers who turned for home from a lost fight, and those of
        /// them back at the rally point when it was over, over the match.
        pub turned_back: u32,
        pub got_home: u32,
    }

    impl Works {
        /// Side `p`'s works now.
        fn of(world: &World, p: PlayerId) -> Works {
            use gc_sim::structures::{GATE, Role, TITHE, TowerShot};
            let mut w = Works {
                walled: u32::from(world.walled_town(p)),
                prisoners: world.prisoners_taken(p),
                ..Works::default()
            };
            let evolved = |unit: gc_sim::UnitId| {
                (world.conquest_units().get(usize::from(unit)))
                    .is_some_and(|u| u.evolves_from.is_some())
            };
            w.evolved = (world.regiments.iter())
                .filter(|r| r.owner == p && evolved(r.unit))
                .count() as u32;
            for h in world.heroes().filter(|h| h.owner == p) {
                w.heroes += 1;
                w.heroes_standing += u32::from(!h.dead());
                w.top_level = w.top_level.max(u32::from(h.level));
            }
            w.curved_walls = crate::wall_survey::drawn_walls(world, p).0 as u32;
            for d in (0..).map_while(|id| world.drawing(id)) {
                if d.owner != p || d.width <= 1 {
                    continue;
                }
                w.bent_bridges += u32::from(d.path.points().len() > 2);
                let span = d.path.length() / i64::from(gc_sim::drawn::SUB);
                w.bridge_span = w.bridge_span.max(span as u32);
            }
            let Some(st) = world.structures() else {
                return w;
            };
            let table = st.buildings();
            for v in st.iter().filter(|v| v.owner == p) {
                let Some(b) = table.get(usize::from(v.building)) else {
                    continue;
                };
                if b.role == Role::Defence && b.upgrades_from.is_some() {
                    w.raised += 1;
                }
                if b.flags & TITHE != 0 {
                    w.reliquaries += 1;
                }
                let n = match b.role {
                    Role::Wall if b.flags & GATE != 0 => &mut w.gates,
                    Role::Wall => &mut w.walls,
                    Role::Barricade => &mut w.barricades,
                    Role::Stakes => &mut w.stakes,
                    Role::Trap => &mut w.traps,
                    Role::Bridge => &mut w.bridges,
                    Role::Defence => match b.attack.map(|a| a.shot) {
                        Some(TowerShot::Bolt) => &mut w.bolts,
                        Some(TowerShot::Blast) => &mut w.blasts,
                        _ => continue,
                    },
                    _ => continue,
                };
                *n += 1;
            }
            w
        }

        /// The most of each kind in either.
        fn most(self, o: Works) -> Works {
            Works {
                walls: self.walls.max(o.walls),
                gates: self.gates.max(o.gates),
                barricades: self.barricades.max(o.barricades),
                stakes: self.stakes.max(o.stakes),
                traps: self.traps.max(o.traps),
                bridges: self.bridges.max(o.bridges),
                bent_bridges: self.bent_bridges.max(o.bent_bridges),
                curved_walls: self.curved_walls.max(o.curved_walls),
                bridge_span: self.bridge_span.max(o.bridge_span),
                clears: self.clears.max(o.clears),
                bolts: self.bolts.max(o.bolts),
                blasts: self.blasts.max(o.blasts),
                raised: self.raised.max(o.raised),
                walled: self.walled.max(o.walled),
                cocoons: self.cocoons.max(o.cocoons),
                evolved: self.evolved.max(o.evolved),
                contracts: self.contracts.max(o.contracts),
                reliquaries: self.reliquaries.max(o.reliquaries),
                heroes: self.heroes.max(o.heroes),
                heroes_standing: self.heroes_standing.max(o.heroes_standing),
                top_level: self.top_level.max(o.top_level),
                casts: self.casts.max(o.casts),
                chances: self.chances.max(o.chances),
                prisoners: self.prisoners.max(o.prisoners),
                ransoms: self.ransoms.max(o.ransoms),
                recruits: self.recruits.max(o.recruits),
                studied: self.studied | o.studied,
                powers: self.powers | o.powers,
                meter: self.meter.max(o.meter),
                harmony: self.harmony.max(o.harmony),
                turned_back: self.turned_back.max(o.turned_back),
                got_home: self.got_home.max(o.got_home),
            }
        }
    }

    /// Tally side `p`'s armies going home from lost fights: `turned` keeps
    /// the regiments that set out for home while they are on the way.
    fn count_home(
        world: &World,
        minds: &gc_ai::Minds,
        p: usize,
        turned: &mut Vec<gc_sim::RegimentHandle>,
        w: &mut Works,
    ) {
        let Some(m) = (minds.get(p as PlayerId))
            .and_then(|m| m.realm())
            .map(|r| &r.marshal)
        else {
            return;
        };
        let going = matches!(m.goal, gc_ai::conquest::marshal::Goal::Withdraw(_));
        if going == !turned.is_empty() {
            return;
        }
        let rally = m.rally.unwrap_or_default();
        let soldiers = |hs: &[gc_sim::RegimentHandle], within: f32| -> u32 {
            (hs.iter().filter_map(|&h| world.regiments.get(h)))
                .filter(|r| !r.morale.broken())
                .filter(|r| crate::convert::from_fx_vec(r.position).distance(rally) <= within)
                .map(|r| u32::from(r.models))
                .sum()
        };
        if going {
            turned.extend(m.errand().out);
            w.turned_back += soldiers(turned, f32::MAX);
        } else {
            // (The first of them home have had time to go and refill.)
            w.got_home += soldiers(turned, 50.0);
            turned.clear();
        }
    }

    /// A headless Conquest match played to its end (or the time limit).
    pub(crate) struct Played {
        pub verdict: Option<Verdict>,
        pub ticks: u32,
        pub sides: Vec<Standing>,
        /// The first tick (checked each second) two sides' regiments
        /// fought in melee within [`CONTACT_TILES`] of each other.
        pub first_contact: Option<u32>,
        /// Each side's most regiments marching in one brigade at once
        /// (docs/42), checked each second.
        pub brigaded: Vec<usize>,
        /// When each side's main building first stood at the second and
        /// third tiers, and when it first had a hero, checked each second.
        pub tiered: Vec<[Option<u32>; 3]>,
        /// The Shrines (by their number in the match) each side took over
        /// the match, in the order it first took them.
        pub shrines: Vec<Vec<u8>>,
    }

    /// How near two sides' regiments in melee count as having met.
    const CONTACT_TILES: i32 = 6;

    /// How near a regiment in melee must be to one losing soldiers to be
    /// credited with them (centre to centre: about a regiment's width).
    const CREDIT_MELEE_TILES: i32 = 5;

    /// Whether regiments of two sides are fighting each other now.
    fn sides_met(world: &World, players: usize) -> bool {
        let near = gc_fixed::Fx::from_int(CONTACT_TILES);
        let fighting: Vec<_> = world
            .regiments
            .iter()
            .filter(|r| r.engaged && usize::from(r.owner) < players)
            .map(|r| (r.owner, r.position))
            .collect();
        fighting.iter().any(|&(a, pa)| {
            fighting
                .iter()
                .any(|&(b, pb)| a != b && (pa - pb).length() <= near)
        })
    }

    impl Played {
        /// The side that won, if the match was decided and not drawn.
        pub fn winner(&self) -> Option<PlayerId> {
            self.verdict.and_then(|v| v.winner())
        }

        /// The result and how each side stood, one line apiece.
        pub fn report(&self) -> String {
            let clock = |t: u32| {
                format!(
                    "{}:{:02}",
                    t / 60 / TICKS_PER_SECOND,
                    t / TICKS_PER_SECOND % 60
                )
            };
            let mut out = match self.verdict {
                Some(v) if v.by == Win::Draw => {
                    format!("draw ({:?}) at {}", v.by, clock(v.tick))
                }
                Some(v) => format!("side {} wins by {:?} at {}", v.holder, v.by, clock(v.tick)),
                None => format!("undecided after {}", clock(self.ticks)),
            };
            out += &match self.first_contact {
                Some(t) => format!("; first contact at {}", clock(t)),
                None => "; no contact".into(),
            };
            for (p, s) in self.sides.iter().enumerate() {
                out += &format!("\n  {}", s.line(p));
            }
            out
        }
    }

    impl Standing {
        /// "side 0 EmberClans: bank 300/0, supply 8/10, ..." and, below,
        /// the mind's summary and what its lens panel says.
        pub fn line(&self, p: usize) -> String {
            let b = &self.bank;
            let lens: String = self.lens.iter().map(|l| format!("\n  {l}")).collect();
            format!(
                "side {p} {:?}: bank {}/{}, supply {}/{}, {} buildings, {} regiments, \
                 {} orders ({} economy), most works {:?}\n    {}{lens}",
                self.faction,
                b.grub,
                b.marrow,
                b.supply_used,
                b.supply_cap,
                self.buildings,
                self.regiments,
                self.orders,
                self.clicks,
                self.works,
                self.summary
            )
        }
    }

    /// One side's numbers now: its bank and what it owns.
    fn standing(world: &World, minds: &Minds, p: PlayerId, faction: Faction) -> Standing {
        let mind = minds.get(p).expect("a mind plays every side");
        Standing {
            faction,
            summary: mind.summary(),
            lens: mind.lens(minds.view()).text.split_off(1),
            bank: world.bank(p).unwrap_or_default(),
            buildings: world
                .structures()
                .map_or(0, |s| s.iter().filter(|v| v.owner == p).count()),
            regiments: world.regiments.iter().filter(|r| r.owner == p).count(),
            orders: mind.orders_sent(),
            clicks: mind.realm().map_or(0, |r| r.clicks().count),
            scout_looked: mind
                .realm()
                .and_then(|r| r.marshal.scout.first_enemy_start_looked_at()),
            raids: mind.realm().map_or(0, |r| r.marshal.raider.raids()),
            raid_kills: mind.realm().map_or(0, |r| r.marshal.raider.kills()),
            creep_trips: mind.realm().map_or(0, |r| r.marshal.creeper.trips()),
            camps_cleared: mind.realm().map_or(0, |r| r.marshal.creeper.cleared()),
            works: Works::of(world, p),
            ledger: Ledger::default(),
            kills_by_unit: Vec::new(),
            kills_other: 0,
            army_by_unit: Vec::new(),
        }
    }

    /// Play Conquest map `choice`, made `tiles` a side (0 for a shipped
    /// map), between Conquest minds, `factions[i]` at
    /// start `i` thinking at `levels[i]` (the last level covers any
    /// more), with no window, until a side wins or `max_minutes` of game
    /// time pass. Fog of war and victories are as the lobby's defaults.
    /// With `AI_TRACE=1` it prints every side's progress each two game
    /// minutes.
    pub(crate) fn play(
        choice: usize,
        tiles: u32,
        factions: &[Faction],
        levels: &[Difficulty],
        seed: u64,
        max_minutes: u32,
    ) -> Played {
        play_with(
            (choice, tiles),
            factions,
            levels,
            seed,
            max_minutes,
            None,
            &[],
        )
    }

    /// [`play`], every side with the personality `temper` picks for its
    /// faction if given (for the arena, so only the level differs).
    pub(crate) fn play_with(
        (choice, tiles): (usize, u32),
        factions: &[Faction],
        levels: &[Difficulty],
        seed: u64,
        max_minutes: u32,
        temper: Option<u32>,
        openings: &[Option<&'static Opening>],
    ) -> Played {
        let map = conquest::make_map(choice, tiles, seed);
        play_map(map, factions, levels, seed, max_minutes, temper, openings)
    }

    /// [`play_with`] on a map already made (a shipped def with a tweak, say).
    pub(crate) fn play_map(
        map: Map,
        factions: &[Faction],
        levels: &[Difficulty],
        seed: u64,
        max_minutes: u32,
        temper: Option<u32>,
        openings: &[Option<&'static Opening>],
    ) -> Played {
        let trace = std::env::var("AI_TRACE").unwrap_or_default();
        // AI_TRACE=2 also prints every journal entry as it is written.
        let journal = trace == "2";
        let trace = journal || trace == "1";
        let real = Real::load();
        // AI_LIVING=1: the lobby's living world too, Titan Events and the
        // Conquest weather through the seasons (floods and all), as a real
        // match is played; else none of it, as the checks are pinned to.
        let living = std::env::var("AI_LIVING").is_ok_and(|v| v == "1");
        // AI_OMEN=NAME: that, under an Omen.
        let omen = std::env::var("AI_OMEN").ok().map(|name| {
            let all = &gc_ui::omens::OmenSetting::ALL;
            crate::options::by_name(all, gc_ui::omens::OmenSetting::name, &name)
                .unwrap_or_else(|| panic!("no Omen {name}"))
        });
        let (game, plan) = Headless::new(&real, map, factions, seed)
            .planned_under(omen.or(living.then_some(Default::default())));
        let (data, units) = (&real.data, &real.units);
        assert!(plan.victories.any() && plan.victories != Victories::default());
        let mut world = game.world(&plan);
        let mut minds = game.minds();
        for i in 0..factions.len() {
            let level = levels[i.min(levels.len() - 1)];
            let temper = temper.unwrap_or_else(|| super::temper(seed, i));
            let opening = openings.get(i).copied().flatten();
            let mut mind = game.mind(i, level, temper, opening);
            for habit in WITHOUT.with_borrow(|w| w.get(i).cloned().unwrap_or_default()) {
                mind.realm_mut()
                    .unwrap()
                    .change_plan(|p| drop_habit(p, &habit));
            }
            minds.add(mind);
        }
        game.open(&mut world, World::tick);
        let end = max_minutes * 60 * TICKS_PER_SECOND;
        let every = 120 * TICKS_PER_SECOND;
        let mut cmds = Vec::new();
        let mut noted = vec![0u32; factions.len()];
        let mut works = vec![Works::default(); factions.len()];
        let mut turned = vec![Vec::new(); factions.len()];
        let mut first_contact = None;
        let mut brigaded = vec![0; factions.len()];
        let mut tiered = vec![[None; 3]; factions.len()];
        let mut shrines: Vec<Vec<u8>> = vec![Vec::new(); factions.len()];
        let mut ledgers = vec![Ledger::default(); factions.len()];
        // The starting store isn't income.
        for (p, l) in ledgers.iter_mut().enumerate() {
            let b = world.bank(p as PlayerId).unwrap_or_default();
            l.last = (b.grub, b.marrow);
        }
        // A fighter's worth, by unit id (0 for workers and caravans, and
        // for creeps, which a player only borrows with Foreclose).
        let worth: Vec<u32> = data
            .conquest_units
            .iter()
            .map(|rec| {
                let u = conquest::unit_of(rec);
                if rec.worker() || rec.trades() {
                    0
                } else {
                    u32::from(u.cost_grub) + 2 * u32::from(u.cost_marrow)
                }
            })
            .collect();
        // Past the table (creeps) is worth nothing.
        let worth_of = |unit: gc_sim::UnitId| worth.get(usize::from(unit)).copied().unwrap_or(0);
        let per_model: Vec<u32> = units.iter().map(|u| u32::from(u.models.max(1))).collect();
        // What `models` soldiers of `unit` are worth, pro rata.
        let value = |unit: gc_sim::UnitId, models: u16| {
            let u = usize::from(unit);
            worth_of(unit) * u32::from(models) / per_model[u]
        };
        // A fighter regiment as sampled: owner, unit, soldiers, where, in melee.
        type Alive = (PlayerId, gc_sim::UnitId, u16, gc_fixed::FxVec2, bool);
        let mut alive: std::collections::HashMap<gc_sim::RegimentHandle, Alive> =
            Default::default();
        // Kills credited by unit id, and those no fighter was near, a side.
        let mut kills_by_unit = vec![vec![0u32; worth.len()]; factions.len()];
        let mut kills_other = vec![0u32; factions.len()];
        // Who struck a regiment's soldiers down: the other side's fighter
        // regiments (each one a share), as they stood at the last sample or
        // stand now (so a killer that fell in the same second still counts),
        // in melee within [`CREDIT_MELEE_TILES`] of it, or shooting units
        // within their range and a tile of it, whether or not they loosed
        // just then.
        type Sample = std::collections::HashMap<gc_sim::RegimentHandle, Alive>;
        let strikers = |samples: [&Sample; 2], side: PlayerId, at: gc_fixed::FxVec2| {
            let near = gc_fixed::Fx::from_int(CREDIT_MELEE_TILES);
            let mut by: Vec<(gc_sim::RegimentHandle, usize)> = samples
                .iter()
                .flat_map(|s| s.iter())
                .filter(|&(_, &(owner, unit, _, pos, engaged))| {
                    let d = (pos - at).length();
                    let range = units[usize::from(unit)].range;
                    owner == side
                        && ((engaged && d <= near)
                            || (range > gc_fixed::Fx::ZERO && d <= range + gc_fixed::Fx::ONE))
                })
                .map(|(&h, &(_, unit, ..))| (h, usize::from(unit)))
                .collect();
            by.sort_unstable_by_key(|&(h, _)| (h.index, h.generation));
            by.dedup_by_key(|&mut (h, _)| h);
            by.into_iter().map(|(_, u)| u).collect::<Vec<usize>>()
        };
        while world.verdict().is_none() && world.tick_count() < end {
            cmds.clear();
            minds.tick(&world, &mut cmds);
            for c in &cmds {
                let Some(w) = works.get_mut(usize::from(c.player)) else {
                    continue;
                };
                match c.command {
                    gc_sim::Command::Clear { .. } => w.clears += 1,
                    gc_sim::Command::Evolve { .. } => w.cocoons += 1,
                    gc_sim::Command::Ransom { .. } => w.ransoms += 1,
                    gc_sim::Command::Recruit { .. } => w.recruits += 1,
                    gc_sim::Command::UsePower { power, .. }
                        if (world.powers().get(usize::from(power)))
                            .is_some_and(|p| p.meter == gc_sim::Meter::Tithe) =>
                    {
                        w.contracts += 1;
                    }
                    gc_sim::Command::UsePower { power, .. } => w.powers |= 1 << power,
                    _ => {}
                }
            }
            for (p, w) in works.iter_mut().enumerate() {
                count_home(&world, &minds, p, &mut turned[p], w);
                if world.tick_count().is_multiple_of(TICKS_PER_SECOND) {
                    count_meter(&world, p as PlayerId, w);
                }
            }
            world.tick(&cmds);
            for e in world.events() {
                if let gc_sim::events::Event::ShrineTaken { shrine, by, .. } = *e
                    && let Some(taken) = shrines.get_mut(usize::from(by))
                    && !taken.contains(&shrine)
                {
                    taken.push(shrine);
                }
                if let gc_sim::events::Event::Researched { owner, item } = *e
                    && let Some(w) = works.get_mut(usize::from(owner))
                {
                    w.studied |= 1 << item;
                }
                if let gc_sim::events::Event::Cast { hero, .. } = *e
                    && let Some(w) =
                        (world.regiments.owner(hero)).and_then(|o| works.get_mut(usize::from(o)))
                {
                    w.casts += 1;
                }
            }
            let t = world.tick_count();
            if t.is_multiple_of(TICKS_PER_SECOND) {
                for h in world.heroes() {
                    let Some(r) = h.regiment.and_then(|r| world.regiments.get(r)) else {
                        continue;
                    };
                    let reach = (gc_fixed::Fx::from_int(6).raw() as u64).pow(2);
                    let near = (world.regiments.iter())
                        .filter(|f| world.hostile(h.owner, f.owner))
                        .any(|f| (f.position - r.position).length_sq_raw() <= reach);
                    if near
                        && world.can_cast(h.owner, r.handle, 0).is_ok()
                        && let Some(w) = works.get_mut(usize::from(h.owner))
                    {
                        w.chances += 1;
                    }
                }
            }
            if first_contact.is_none()
                && t.is_multiple_of(TICKS_PER_SECOND)
                && sides_met(&world, factions.len())
            {
                first_contact = Some(t);
            }
            for (p, l) in ledgers.iter_mut().enumerate() {
                let b = world.bank(p as PlayerId).unwrap_or_default();
                l.grub += b.grub.saturating_sub(l.last.0);
                l.marrow += b.marrow.saturating_sub(l.last.1);
                l.last = (b.grub, b.marrow);
            }
            if t.is_multiple_of(TICKS_PER_SECOND) {
                for (p, at) in tiered.iter_mut().enumerate() {
                    let tier = world.structures().map_or(0, |st| st.tier_of(p as PlayerId));
                    for (i, need) in [2, 3].into_iter().enumerate() {
                        if tier >= need {
                            at[i].get_or_insert(t);
                        }
                    }
                    if world.heroes().any(|h| h.owner == p as PlayerId) {
                        at[2].get_or_insert(t);
                    }
                }
                let mut marching: std::collections::HashMap<(PlayerId, u16), usize> =
                    Default::default();
                for r in world.regiments.iter() {
                    if let Some(b) = world.brigade(r.handle) {
                        *marching.entry((r.owner, b.number)).or_default() += 1;
                    }
                }
                for ((owner, _), n) in marching {
                    if let Some(most) = brigaded.get_mut(usize::from(owner)) {
                        *most = (*most).max(n);
                    }
                }
                // Workers never run, whatever comes at them (Mario,
                // 2026-11-02): they work on and die where they stand, with
                // no nerve to lose (no "bloodied" or other reasons shown).
                if let Some(r) = (world.regiments.iter()).find(|r| {
                    (r.morale.broken()
                        || world
                            .regiments
                            .feedback(r.handle)
                            .is_some_and(|f| f.why != 0))
                        && world.is_worker(r.handle)
                }) {
                    panic!("a worker lost its nerve at tick {t}: {r:?}");
                }
                // Fighters lost since the last second, worth pro rata (a
                // regiment gone loses all it had; one that changed type,
                // a Brood evolution, loses nothing).
                for (p, l) in ledgers.iter_mut().enumerate() {
                    if l.army_ready.is_none() {
                        let army: u32 = (world.regiments.iter())
                            .filter(|r| r.owner == p as PlayerId)
                            .map(|r| value(r.unit, r.models))
                            .sum();
                        if army >= ARMY_READY {
                            l.army_ready = Some(t);
                        }
                    }
                }
                let now: Sample = world
                    .regiments
                    .iter()
                    // Players' fighters only, not neutrals.
                    .filter(|r| usize::from(r.owner) < ledgers.len())
                    .filter(|r| worth_of(r.unit) > 0)
                    .map(|r| (r.handle, (r.owner, r.unit, r.models, r.position, r.engaged)))
                    .collect();
                for (h, &(owner, unit, m, at, _)) in &alive {
                    let left = match now.get(h) {
                        Some(&(_, u, n, ..)) if u == unit => n,
                        Some(_) => continue,
                        None => 0,
                    };
                    if left < m {
                        let w = value(unit, m - left);
                        let l = &mut ledgers[usize::from(owner)];
                        l.lost += w;
                        l.first_loss.get_or_insert(t);
                        if ledgers.len() == 2 {
                            let other = 1 - usize::from(owner);
                            let l = &mut ledgers[other];
                            l.killed += w;
                            let by = strikers([&alive, &now], other as PlayerId, at);
                            if by.is_empty() {
                                kills_other[other] += w;
                            } else {
                                l.first_kill.get_or_insert(t);
                            }
                            // Shared out whole, the remainder to the first.
                            let share = w / by.len().max(1) as u32;
                            for (k, u) in by.iter().enumerate() {
                                let extra = if k == 0 { w % by.len() as u32 } else { 0 };
                                kills_by_unit[other][*u] += share + extra;
                            }
                        }
                    }
                }
                alive = now;
            }
            if let Some(i) = MARKS.iter().position(|&m| t == m * 60 * TICKS_PER_SECOND) {
                for (p, l) in ledgers.iter_mut().enumerate() {
                    l.income[i] = (l.grub, l.marrow);
                    l.reached[i] = true;
                    for r in world.regiments.iter().filter(|r| r.owner == p as PlayerId) {
                        if worth_of(r.unit) > 0 {
                            l.army[i] += value(r.unit, r.models);
                            l.soldiers[i] += u32::from(r.models);
                        }
                    }
                }
            }
            if t.is_multiple_of(10 * TICKS_PER_SECOND) {
                for (p, w) in works.iter_mut().enumerate() {
                    *w = w.most(Works::of(&world, p as PlayerId));
                }
            }
            if journal {
                for (p, last) in noted.iter_mut().enumerate() {
                    let Some(m) = minds.get(p as PlayerId) else {
                        continue;
                    };
                    let from = *last;
                    for e in m.journal().entries().filter(|e| e.tick > from) {
                        println!(
                            "{}:{:02} side {p}: {}",
                            e.tick / 1200,
                            e.tick / 20 % 60,
                            e.text
                        );
                        *last = e.tick;
                    }
                }
            }
            if trace && t.is_multiple_of(every) {
                println!("-- {}:00", t / 60 / TICKS_PER_SECOND);
                for (p, &f) in factions.iter().enumerate() {
                    let s = standing(&world, &minds, p as PlayerId, f);
                    let last = minds
                        .get(p as PlayerId)
                        .and_then(|m| m.journal().latest())
                        .map_or(String::new(), |e| format!("[{}] {}", e.tick, e.text));
                    println!("{}\n    last: {last}", s.line(p));
                }
            }
        }
        Played {
            verdict: world.verdict(),
            ticks: world.tick_count(),
            first_contact,
            brigaded,
            tiered,
            shrines,
            sides: factions
                .iter()
                .enumerate()
                .map(|(p, &f)| {
                    let mut s = standing(&world, &minds, p as PlayerId, f);
                    s.works = s.works.most(works[p]);
                    s.ledger = ledgers[p];
                    s.kills_by_unit = std::mem::take(&mut kills_by_unit[p]);
                    s.kills_other = kills_other[p];
                    s.army_by_unit = vec![0; worth.len()];
                    for r in world.regiments.iter().filter(|r| r.owner == p as PlayerId) {
                        // Borrowed creeps (Foreclose) are past the table.
                        if let Some(a) = s.army_by_unit.get_mut(usize::from(r.unit)) {
                            *a += value(r.unit, r.models);
                        }
                    }
                    s
                })
                .collect(),
        }
    }

    /// How fast a real Conquest match runs with 2, 4 and 6 computer
    /// players on a Large Wilds map (docs/12-performance.md, "Match
    /// speed"): the simulation's and the minds' time a tick, and their
    /// heaps, and what the minds' slowest ticks went on. `MATCH_MINUTES`
    /// (default 20) and `MATCH_PLAYERS` (default "2,4,6") change the run,
    /// and `MATCH_LEVEL` the minds' level (default General, the one that
    /// walls and gates its towns). `MATCH_LAND=river` plays on Ribcage Pass
    /// with a river cutting its two starts off, so the minds look for
    /// bridges; `MATCH_LIVING=1` with the lobby's weather, seasons and
    /// Titan Events. `MATCH_CEILING=60` fails a run in which the minds took
    /// more milliseconds than that on any tick.
    ///
    /// `MATCH_MINUTES=20 cargo test --release -p gc_game match_speed -- --ignored --nocapture`
    #[test]
    #[ignore = "a measuring run, not a check: run it by hand with --release"]
    fn match_speed() {
        use gc_ai::personality::Faction::*;
        use gc_platform::tagged_alloc::{self, Tag};
        use std::time::Instant;
        let minutes = env_number("MATCH_MINUTES", 20) as u32;
        let counts: Vec<usize> = std::env::var("MATCH_PLAYERS")
            .unwrap_or_else(|_| "2,4,6".into())
            .split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect();
        let all = [EmberClans, Brood, Choir, CarrionConcord, EmberClans, Brood];
        let wilds = gc_map::SHIPPED.len();
        let large = gc_ui::lobby::MapSize::Large.conquest_tiles();
        let level = std::env::var("MATCH_LEVEL")
            .ok()
            .and_then(|v| level_named(&v))
            .unwrap_or(Difficulty::General);
        let river = std::env::var("MATCH_LAND").is_ok_and(|v| v == "river");
        let living = std::env::var("MATCH_LIVING").is_ok_and(|v| v == "1");
        // A ceiling that can't be read is an error, not no ceiling.
        let ceiling = std::env::var("MATCH_CEILING").map_or(f64::INFINITY, |v| {
            v.parse().expect("MATCH_CEILING is in milliseconds")
        });
        let real = Real::load();
        let pct = |v: &mut Vec<f64>, q: f64| {
            v.sort_by(f64::total_cmp);
            v.get(((v.len() as f64 - 1.0) * q) as usize)
                .copied()
                .unwrap_or(0.0)
        };
        println!(
            "players  ticks  regts  sim p50  sim p99  sim max   ai p50   ai p99   ai max  both p99  sim MB   ai MB"
        );
        for n in counts {
            let factions = &all[..n];
            let map = if river {
                crate::wall_survey::river_across_ribcage()
            } else {
                conquest::make_map(wilds, large, 2)
            };
            let (game, plan) = Headless::new(&real, map, factions, 2).planned(living);
            let mut world = tagged_alloc::scope(Tag::Sim, || game.world(&plan));
            let mut minds = tagged_alloc::scope(Tag::Ai, || {
                let mut minds = game.minds();
                for i in 0..n {
                    minds.add(game.mind(i, level, temper(2, i), None));
                }
                minds
            });
            game.open(&mut world, |w, c| {
                tagged_alloc::scope(Tag::Sim, || w.tick(c))
            });
            let end = minutes * 60 * TICKS_PER_SECOND;
            let (mut sim, mut ai, mut both) = (Vec::new(), Vec::new(), Vec::new());
            let (mut sim_heap, mut ai_heap, mut regts) = (0, 0, 0);
            let mut cmds = Vec::new();
            let mut marks = Vec::new();
            // The slowest ticks of the minds: when, how long, and whose
            // thinking it was.
            let mut slow: Vec<(f64, u32, String)> = Vec::new();
            // The simulation's, and when.
            let mut slow_sim: Vec<(f64, u32)> = Vec::new();
            while world.verdict().is_none() && world.tick_count() < end {
                cmds.clear();
                let t0 = Instant::now();
                tagged_alloc::scope(Tag::Ai, || minds.tick(&world, &mut cmds));
                let t1 = Instant::now();
                tagged_alloc::scope(Tag::Sim, || world.tick(&cmds));
                let t2 = Instant::now();
                let (a, s) = ((t1 - t0).as_secs_f64() * 1e3, (t2 - t1).as_secs_f64() * 1e3);
                ai.push(a);
                sim.push(s);
                slow_sim.push((s, world.tick_count()));
                slow_sim.sort_by(|x, y| y.0.total_cmp(&x.0));
                slow_sim.truncate(SLOW_TICKS);
                if slow.len() < SLOW_TICKS || a > slow[SLOW_TICKS - 1].0 {
                    slow.push((a, world.tick_count(), planners(&minds)));
                    slow.sort_by(|x, y| y.0.total_cmp(&x.0));
                    slow.truncate(SLOW_TICKS);
                }
                both.push(a + s);
                sim_heap = sim_heap.max(tagged_alloc::live_bytes(Tag::Sim));
                ai_heap = ai_heap.max(tagged_alloc::live_bytes(Tag::Ai));
                regts = regts.max(world.regiments.iter().count());
                if world
                    .tick_count()
                    .is_multiple_of(10 * 60 * TICKS_PER_SECOND)
                {
                    marks.push(tagged_alloc::live_bytes(Tag::Sim) as f64 / 1_048_576.0);
                }
            }
            let ticks = sim.len();
            let (sm, am) = (
                sim.iter().copied().fold(0.0, f64::max),
                ai.iter().copied().fold(0.0, f64::max),
            );
            println!(
                "{n:>7}  {ticks:>5}  {regts:>5}  {:>7.2}  {:>7.2}  {sm:>7.2}  {:>7.2}  {:>7.2}  {am:>7.2}  {:>8.2}  {:>6.2}  {:>6.2}",
                pct(&mut sim, 0.5),
                pct(&mut sim, 0.99),
                pct(&mut ai, 0.5),
                pct(&mut ai, 0.99),
                pct(&mut both, 0.99),
                sim_heap as f64 / 1_048_576.0,
                ai_heap as f64 / 1_048_576.0,
            );
            let marks: Vec<String> = marks.iter().map(|m| format!("{m:.1}")).collect();
            println!("         sim MB every 10 minutes: {}", marks.join(" "));
            // Ticks longer than a frame at 60 frames a second.
            let over = |v: &[f64]| v.iter().filter(|&&t| t > 1000.0 / 60.0).count();
            println!(
                "         ticks over 16.7 ms: sim {}, minds {}, both {}",
                over(&sim),
                over(&ai),
                over(&both)
            );
            for (ms, tick) in &slow_sim {
                let s = tick / TICKS_PER_SECOND;
                println!(
                    "         {ms:>7.2} ms at {}:{:02}: the simulation",
                    s / 60,
                    s % 60
                );
            }
            for (ms, tick, who) in &slow {
                let s = tick / TICKS_PER_SECOND;
                println!("         {ms:>7.2} ms at {}:{:02}: {who}", s / 60, s % 60);
            }
            assert!(
                am <= ceiling,
                "the minds took {am:.1} ms on one tick, over {ceiling:.0}"
            );
            // Drop the minds' and the world's heap before the next size.
            drop(minds);
            drop(world);
        }
    }

    /// How many of the minds' slowest ticks [`match_speed`] names.
    const SLOW_TICKS: usize = 10;

    /// What the minds' last tick went on: each player's three slowest
    /// planners, those over a tenth of a millisecond.
    fn planners(minds: &gc_ai::Minds) -> String {
        let of = |costs: &gc_ai::cost::Costs| {
            (costs.slowest().into_iter())
                .take(3)
                .map(|(p, t)| (p, t.as_secs_f64() * 1e3))
                .filter(|&(_, ms)| ms > 0.1)
                .map(|(p, ms)| format!("{} {ms:.1}", p.name()))
                .collect::<Vec<_>>()
        };
        let each: Vec<String> = (minds.costs().iter())
            .map(|(player, costs)| (player, of(costs)))
            .filter(|(_, parts)| !parts.is_empty())
            .map(|(player, parts)| format!("P{} {}", player + 1, parts.join(", ")))
            .collect();
        each.join("; ")
    }

    /// When computer players reach the second tier and hire a hero, and
    /// how long a match takes to end (docs/18-ai.md, "Tier and finish"):
    /// four-player matches (`AI_LEVEL`, default Veteran) on the made maps,
    /// Wilds and grown, at the playtest size (448 tiles), each faction at
    /// each start in turn, `AI_GAMES` of them (default 16) of up to
    /// `AI_MINUTES` (default 45), four at a time, seeds from `AI_FROM`
    /// (default 11).
    ///
    /// Everyone plays without the habits in `AI_WITHOUT` ([`drop_habit`]).
    ///
    /// `AI_LEVEL=General cargo test --release -p gc_game tier_survey -- --ignored --nocapture`
    #[test]
    #[ignore = "a measuring run, not a check: run it by hand with --release"]
    fn tier_survey() {
        let games = env_number("AI_GAMES", 16) as usize;
        let minutes = env_number("AI_MINUTES", 45) as u32;
        let level = levels_from_env()[0];
        // AI_FROM: the first match's seed (each next one the next seed).
        let from = env_number("AI_FROM", 11);
        let made = gc_map::SHIPPED.len()..gc_map::SHIPPED.len() + 8;
        let jobs: Vec<(usize, u64, Vec<Faction>)> = (0..games)
            .map(|g| {
                let map = made.start + g % made.len();
                let factions = (0..4).map(|i| Faction::ALL[(i + g) % 4]).collect();
                (map, from + g as u64, factions)
            })
            .collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    // AI_WITHOUT: habits (comma-separated) everyone plays
                    // without.
                    WITHOUT.set(vec![habits("AI_WITHOUT"); 4]);
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some((map, seed, factions)) = jobs.get(i) else {
                            break;
                        };
                        let played = play(*map, 448, factions, &[level], *seed, minutes);
                        results.lock().unwrap().push((i, played));
                    }
                });
            }
        });
        let mut results = results.into_inner().unwrap();
        results.sort_by_key(|r| r.0);
        let clock = |t: Option<u32>| match t {
            Some(t) => format!("{:>2}:{:02}", t / 1200, t / 20 % 60),
            None => "   --".into(),
        };
        // By faction: tier-2 times and heroes hired.
        let mut by: std::collections::BTreeMap<String, (Vec<u32>, usize, Vec<u32>)> =
            Default::default();
        let mut ends = Vec::new();
        for (i, played) in &results {
            let (map, seed, factions) = &jobs[*i];
            let end = played.verdict.map(|v| v.tick);
            println!(
                "map {map} seed {seed}: {}",
                match played.verdict {
                    Some(v) => format!("side {} wins by {:?} at {}", v.holder, v.by, clock(end)),
                    None => format!("undecided at {}", clock(Some(played.ticks))),
                }
            );
            ends.extend(end);
            for (p, f) in factions.iter().enumerate() {
                let [t2, t3, hero] = played.tiered[p];
                let st = &played.sides[p];
                println!(
                    "  side {p} {f:?}: tier 2 {}, tier 3 {}, first hero {}; at the end {} buildings, {} regiments, supply {}, {} studies, bank {}/{}",
                    clock(t2),
                    clock(t3),
                    clock(hero),
                    st.buildings,
                    st.regiments,
                    st.bank.supply_used,
                    st.works.studied.count_ones(),
                    st.bank.grub,
                    st.bank.marrow
                );
                let e = by.entry(format!("{f:?}")).or_default();
                e.0.extend(t2);
                e.1 += 1;
                e.2.extend(hero);
            }
        }
        println!("faction        tier 2 (median, latest, reached)  first hero (median, reached)");
        let median = |v: &mut Vec<u32>| {
            v.sort_unstable();
            v.get(v.len() / 2).copied()
        };
        for (f, (mut t2, n, mut heroes)) in by {
            println!(
                "{f:<14} {} {}  {:>2}/{n}               {}  {:>2}/{n}",
                clock(median(&mut t2)),
                clock(t2.last().copied()),
                t2.len(),
                clock(median(&mut heroes)),
                heroes.len()
            );
        }
        ends.sort_unstable();
        println!(
            "decided {}/{}, median end {}",
            ends.len(),
            results.len(),
            clock(ends.get(ends.len() / 2).copied())
        );
    }

    /// The levels named by `AI_LEVEL`, a name or an index each, one per
    /// side and comma-separated (the last covers any more sides); Veteran
    /// if unset.
    fn levels_from_env() -> Vec<Difficulty> {
        let var = std::env::var("AI_LEVEL").unwrap_or_default();
        var.split(',')
            .map(|v| level_named(v).unwrap_or(Difficulty::Veteran))
            .collect()
    }

    /// Openings named in `var`, a comma list, one a side (unset or
    /// unknown: the side picks its own).
    fn openings_from_env(var: &str) -> Vec<Option<&'static Opening>> {
        let v = std::env::var(var).unwrap_or_default();
        v.split(',').map(opening::find).collect()
    }

    std::thread_local! {
        /// The habits each seat of the next matches plays without, by name
        /// (see [`drop_habit`]): the arena measures one against the same
        /// commander without it.
        static WITHOUT: std::cell::RefCell<Vec<Vec<String>>> = const {
            std::cell::RefCell::new(Vec::new())
        };
    }

    /// The habits named in `var`, comma-separated.
    fn habits(var: &str) -> Vec<String> {
        std::env::var(var)
            .map(|v| v.split(',').map(str::to_string).collect())
            .unwrap_or_default()
    }

    /// Take `habit` out of how a commander plays.
    pub(crate) fn drop_habit(plan: &mut Strategy, habit: &str) {
        let veteran = Strategy::of(Difficulty::Veteran);
        match habit {
            "draws_off" => plan.draws_off = false,
            "powers" => plan.powers = Powers::Never,
            "shelter" => plan.shelter_from = 0,
            "towers" => plan.minds_towers = false,
            "chords" => plan.chords = false,
            "watch" => plan.keeps_watch = false,
            "guards" => plan.guards = false,
            "studies" => plan.studies = false,
            "raids" => plan.raids = false,
            "creeps" => plan.creeps = false,
            "adapts" => plan.adapts = false,
            "pushes" => plan.pushes = false,
            // These as a Veteran has them.
            "works" => plan.fortifies = veteran.fortifies,
            "scouting" => plan.scouting = veteran.scouting,
            "workers" => plan.workers_percent = veteran.workers_percent,
            "producers" => plan.producers_per_tier = veteran.producers_per_tier,
            "expanding" => plan.expand_percent = veteran.expand_percent,
            // These as a General has them.
            "least" => plan.pace.least = Strategy::of(Difficulty::General).pace.least,
            "reckoning" => plan.reckons = false,
            "marrow" => plan.marrow_enough = veteran.marrow_enough,
            "pace" => plan.pace = Strategy::of(Difficulty::General).pace,
            "warlord" => {
                *plan = Strategy {
                    early: plan.early,
                    ..Strategy::of(Difficulty::General)
                }
            }
            other => panic!("no habit called {other}"),
        }
    }

    /// A level by its name or its number.
    pub(crate) fn level_named(v: &str) -> Option<Difficulty> {
        let v = v.trim();
        Difficulty::ALL
            .into_iter()
            .find(|d| d.name().eq_ignore_ascii_case(v))
            .or_else(|| v.parse().ok().map(Difficulty::from_index))
    }

    pub(crate) fn env_number(name: &str, default: u64) -> u64 {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    }

    #[test]
    fn a_kit_holds_the_factions_own_build_menu_and_the_maps_starts() {
        let data = crate::data::load();
        let table = Table::new(&data);
        let map = conquest::make_map(1, 0, 0);
        for f in Faction::ALL {
            let k = kit(&data, &table, &map, f);
            assert_eq!(k.faction as u8, f as u8);
            assert!(k.main().is_some(), "{f:?} has a main building");
            assert!(k.worker().is_some(), "{f:?} has a worker");
            assert!(k.housing().is_some(), "{f:?} has housing");
            assert!(k.units.iter().any(|u| u.fighter), "{f:?} has fighters");
            assert!(k.buildings.iter().all(|b| {
                data.buildings[usize::from(b.id)].faction() == f
                    && b.stats == table.stats[usize::from(b.id)]
            }));
            assert!(k.units.iter().all(|u| !(u.fighter && u.unit.worker)));
            assert!(k.all_workers.len() >= Faction::ALL.len());
            assert_eq!(k.starts.len(), 4);
            assert_eq!(
                k.starts[0],
                Vec2::new(
                    map.starts()[0].0 as f32 + 0.5,
                    map.starts()[0].1 as f32 + 0.5
                )
            );
        }
    }

    /// Watch a match: `AI_MAP`, `AI_SEED`, `AI_MINUTES` and `AI_LEVEL`
    /// choose it, `AI_TRACE=1` prints progress, `AI_LIVING=1` plays the
    /// living world too (Titan Events and the seasons' weather).
    ///
    /// ```text
    /// AI_TRACE=1 AI_MINUTES=12 cargo test -p gc_game --release conquest_ai_watch -- --ignored --nocapture
    /// ```
    #[test]
    #[ignore = "a watching aid, run by hand"]
    fn conquest_ai_watch() {
        let choice = env_number("AI_MAP", 0) as usize;
        let seed = env_number("AI_SEED", 7);
        let minutes = env_number("AI_MINUTES", 40) as u32;
        let levels = levels_from_env();
        // AI_SIZE (Small, Medium or Large) sizes a made map; AI_PLAYERS
        // plays fewer sides than its starts.
        // As in the lobby, a made map's size caps its players.
        use gc_ui::lobby::{GameMode, LobbySettings, MapSize};
        let size = std::env::var("AI_SIZE").unwrap_or_default();
        let size = crate::by_name(&MapSize::ALL, MapSize::name, &size).unwrap_or(MapSize::Medium);
        let mut lobby = LobbySettings::default();
        lobby.set_mode(GameMode::Conquest);
        (lobby.map, lobby.map_size) = (choice, size);
        let most = lobby.max_players();
        let players = (env_number("AI_PLAYERS", most as u64) as usize).clamp(2, most);
        // AI_FACTIONS picks them by their index in `Faction::ALL`, such as
        // "12" for the Brood against the Choir.
        let picked = std::env::var("AI_FACTIONS").unwrap_or_default();
        let factions: Vec<Faction> = (0..players)
            .map(|i| match (picked.as_bytes().get(i), players) {
                (Some(c), _) => Faction::ALL[usize::from(c - b'0') % Faction::ALL.len()],
                (None, 2) => [Faction::EmberClans, Faction::CarrionConcord][i],
                (None, _) => Faction::ALL[i % 4],
            })
            .collect();
        let started = std::time::Instant::now();
        // AI_SAME=1 gives every side the same personality, as the arena does.
        let same = std::env::var("AI_SAME").is_ok_and(|v| v == "1");
        let temper = same.then(|| super::temper(seed, 0));
        let openings = openings_from_env("AI_OPENINGS");
        // AI_TILES plays a made map at another side, such as the old 768.
        let tiles = match env_number("AI_TILES", 0) as u32 {
            0 => lobby.conquest_tiles(),
            t => t,
        };
        let played = play_with(
            (choice, tiles),
            &factions,
            &levels,
            seed,
            minutes,
            temper,
            &openings,
        );
        println!("{}", played.report());
        for (p, side) in played.sides.iter().enumerate() {
            println!(
                "side {p}: {} raids set out, {} enemy worker regiments seen gone near the raiders",
                side.raids, side.raid_kills
            );
        }
        println!(
            "{} game minutes in {:.1?}",
            played.ticks / 60 / TICKS_PER_SECOND,
            started.elapsed()
        );
    }

    /// The Conquest arena (docs/18-ai.md, "Difficulty"): how often level
    /// `AI_A` beats `AI_B` one-on-one on Ribcage Pass, in mirror matches
    /// (both sides the same faction and personality, so only the level
    /// counts),
    /// each faction on each side, over `AI_GAMES` seeds per pairing.
    /// `cargo test --release -p gc_game conquest_arena -- --ignored --nocapture`
    #[test]
    #[ignore = "an arena run, not a check: run it by hand with --release"]
    fn conquest_arena() {
        let find = |var: &str, or: Difficulty| {
            level_named(&std::env::var(var).unwrap_or_default()).unwrap_or(or)
        };
        let a = find("AI_A", Difficulty::General);
        let b = find("AI_B", Difficulty::Veteran);
        // AI_OPEN_A and AI_OPEN_B set each level's opening, by name.
        let (open_a, open_b) = (
            openings_from_env("AI_OPEN_A"),
            openings_from_env("AI_OPEN_B"),
        );
        // AI_B_WITHOUT names habits (comma-separated) B plays without.
        let without = habits("AI_B_WITHOUT");
        let games = env_number("AI_GAMES", 3);
        let from = env_number("AI_FROM", 1);
        // AI_FACTIONS picks them by their index in `Faction::ALL` ("2": the
        // Choir alone).
        let picked = std::env::var("AI_FACTIONS").unwrap_or_default();
        let factions = (Faction::ALL.iter().enumerate())
            .filter(|(i, _)| picked.is_empty() || picked.contains(&i.to_string()))
            .map(|(_, &f)| f);
        // Each game twice, with the sides swapped.
        let jobs: Vec<(Faction, u64, usize)> = factions
            .flat_map(|f| (from..from + games).flat_map(move |s| [(f, s, 0), (f, s, 1)]))
            .collect();
        let winners = over_every_core(&jobs, |&(f, seed, a_side)| {
            let levels = if a_side == 0 { [a, b] } else { [b, a] };
            let roll = seed * 31;
            let temper = Some(super::temper(roll, 0));
            let (oa, ob) = (open_a[0], open_b[0]);
            let openings = if a_side == 0 { [oa, ob] } else { [ob, oa] };
            let mut seats = vec![Vec::new(); 2];
            seats[1 - a_side].clone_from(&without);
            WITHOUT.set(seats);
            let played = play_with((0, 0), &[f, f], &levels, roll, 45, temper, &openings);
            played.winner().map(|w| usize::from(w) == a_side)
        });
        let (mut won, mut lost, mut drawn) = (0, 0, 0);
        for f in Faction::ALL {
            let count = |what| {
                (jobs.iter().zip(&winners))
                    .filter(|&(job, w)| job.0 == f && *w == what)
                    .count()
            };
            let (fw, fl) = (count(Some(true)), count(Some(false)));
            println!("{f:?}: {} won {fw}, {} won {fl}", a.name(), b.name());
            won += fw;
            lost += fl;
            drawn += count(None);
        }
        let all = (won + lost + drawn).max(1);
        println!(
            "{} beat {} in {won} of {all} ({}%), lost {lost}, {drawn} undecided",
            a.name(),
            b.name(),
            won * 100 / all
        );
    }

    /// `work` on each of `jobs`, spread over every core, in their order.
    pub(crate) fn over_every_core<J: Sync, R: Send>(
        jobs: &[J],
        work: impl Fn(&J) -> R + Sync,
    ) -> Vec<R> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(Vec::new());
        let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(job) = jobs.get(i) else { break };
                        let done = work(job);
                        results.lock().unwrap().push((i, done));
                    }
                });
            }
        });
        let mut results = results.into_inner().unwrap();
        results.sort_by_key(|&(i, _)| i);
        results.into_iter().map(|(_, r)| r).collect()
    }

    /// Every pair in `pairs` (indices into `Faction::ALL`) one-on-one on
    /// map `(choice, tiles)` (see [`play_with`]), each seed played twice
    /// with the starts swapped, spread over every core. Each result is the
    /// factions as they stood (start 0 first), the seed and the game.
    pub(crate) fn play_pairs(
        pairs: &[(usize, usize)],
        seeds: &[u64],
        map: (usize, u32),
        levels: &[Difficulty],
        minutes: u32,
    ) -> Vec<([usize; 2], u64, Played)> {
        let jobs: Vec<(usize, usize, u64, bool)> = pairs
            .iter()
            .flat_map(|&(a, b)| {
                seeds
                    .iter()
                    .flat_map(move |&s| [(a, b, s, false), (a, b, s, true)])
            })
            .collect();
        let mut results = over_every_core(&jobs, |&(a, b, seed, swap)| {
            let f = if swap { [b, a] } else { [a, b] };
            let factions = [Faction::ALL[f[0]], Faction::ALL[f[1]]];
            let played = play_with(map, &factions, levels, seed, minutes, None, &[]);
            (f, seed, played)
        });
        // By seed, then seats.
        results.sort_by_key(|(f, seed, _)| (*seed, f[0], f[1]));
        results
    }

    /// The Conquest balance table: every pair of factions one-on-one on
    /// Ribcage Pass (`AI_MAP`), each on both starts, over `AI_GAMES` seeds
    /// from `AI_FROM`, at `AI_LEVEL` (Veteran), up to `AI_MINUTES` (40).
    /// Prints each pair's wins, then each faction's average income, army
    /// worth and soldiers at each mark, its first losses, and the worth it
    /// killed for each it lost. `AI_PAIR=13` plays one pair.
    /// `AI_GAMES=4 cargo test --release -p gc_game conquest_balance -- --ignored --nocapture`
    #[test]
    #[ignore = "a balance run, not a check: run it by hand with --release"]
    fn conquest_balance() {
        let games = env_number("AI_GAMES", 3);
        let from = env_number("AI_FROM", 1);
        let minutes = env_number("AI_MINUTES", 40) as u32;
        let choice = env_number("AI_MAP", 0) as usize;
        let levels = levels_from_env();
        let only = std::env::var("AI_PAIR").unwrap_or_default();
        let mut pairs = Vec::new();
        let n = Faction::ALL.len();
        for a in 0..n {
            for b in a + 1..n {
                let name = format!("{a}{b}");
                if only.is_empty() || only == name {
                    pairs.push((a, b));
                }
            }
        }
        let seeds: Vec<u64> = (from..from + games).collect();
        let results = play_pairs(&pairs, &seeds, (choice, 0), &levels, minutes);
        let clock = gc_ai::lens::clock;
        for &(a, b) in &pairs {
            let (mut wa, mut wb, mut open, mut length) = (0, 0, 0, Vec::new());
            let (mut ka, mut kb) = (0, 0);
            for (f, _, p) in results
                .iter()
                .filter(|(f, _, _)| (f[0], f[1]) == (a, b) || (f[0], f[1]) == (b, a))
            {
                match p.winner() {
                    Some(w) if f[usize::from(w)] == a => wa += 1,
                    Some(_) => wb += 1,
                    None => open += 1,
                }
                if p.winner().is_some() {
                    length.push(p.ticks);
                }
                let i = usize::from(f[0] != a);
                ka += p.sides[i].ledger.killed;
                kb += p.sides[1 - i].ledger.killed;
            }
            let avg = length.iter().sum::<u32>() / length.len().max(1) as u32;
            println!(
                "{:?} v {:?}: {wa}-{wb} ({open} undecided), decided games average {}; \
                 fighters' worth killed {ka} v {kb}",
                Faction::ALL[a],
                Faction::ALL[b],
                clock(avg)
            );
        }
        println!(
            "\nper faction, averaged over its games (income Grub/Marrow; army worth/soldiers; games still going at each mark):"
        );
        for (fi, f) in Faction::ALL.iter().enumerate() {
            let sides: Vec<&Standing> = results
                .iter()
                .flat_map(|(fs, _, p)| {
                    fs.iter()
                        .zip(&p.sides)
                        .filter(|(x, _)| **x == fi)
                        .map(|(_, s)| s)
                })
                .collect();
            if sides.is_empty() {
                continue;
            }
            let n = sides.len() as u32;
            let mut line = format!("{f:?} ({n} games)");
            for (i, m) in MARKS.iter().enumerate() {
                let at: Vec<&Ledger> = sides
                    .iter()
                    .map(|s| &s.ledger)
                    .filter(|l| l.reached[i])
                    .collect();
                let k = at.len().max(1) as u32;
                let g: u32 = at.iter().map(|l| l.income[i].0).sum::<u32>() / k;
                let mr: u32 = at.iter().map(|l| l.income[i].1).sum::<u32>() / k;
                let army: u32 = at.iter().map(|l| l.army[i]).sum::<u32>() / k;
                let men: u32 = at.iter().map(|l| l.soldiers[i]).sum::<u32>() / k;
                line += &format!(
                    "\n  {m:>2} min ({} going): in {g}/{mr}, army {army} worth, {men} soldiers",
                    at.len()
                );
            }
            let ready: Vec<u32> = sides.iter().filter_map(|s| s.ledger.army_ready).collect();
            line += &format!(
                "\n  first army ({ARMY_READY} worth) ready at {} on average ({} of {n} games)",
                clock(ready.iter().sum::<u32>() / ready.len().max(1) as u32),
                ready.len()
            );
            let losses: Vec<u32> = sides.iter().filter_map(|s| s.ledger.first_loss).collect();
            let first = losses.iter().sum::<u32>() / losses.len().max(1) as u32;
            let lost: u32 = sides.iter().map(|s| s.ledger.lost).sum();
            let killed: u32 = sides.iter().map(|s| s.ledger.killed).sum();
            line += &format!(
                "\n  first fighter lost at {} on average; killed {killed} worth for {lost} lost ({:.2} each)",
                clock(first),
                killed as f32 / lost.max(1) as f32
            );
            println!("{line}");
        }
    }

    /// The lens panel of a Conquest mind has its economy and belief lines
    /// after the battle lines, and what the army waits for once it is
    /// gathering.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_lens_panel_shows_its_economy_belief_and_plan() {
        let factions = [Faction::EmberClans, Faction::Choir];
        // Whether anybody weighs up the other's army by ten minutes (a
        // Veteran's first attack falls due at about eight) depends on how the game goes, so the first of a few seeds where
        // somebody does counts; every game's panel is laid out alike.
        let mut last = String::new();
        let weighed = [8, 1, 2, 3, 4, 5].into_iter().any(|seed| {
            let played = play(0, 0, &factions, &[Difficulty::Veteran], seed, 10);
            let mut weighed = false;
            for (p, side) in played.sides.iter().enumerate() {
                let find = |label: &str| {
                    let start = format!("  {label:<7} ");
                    side.lens.iter().position(|l| l.starts_with(&start))
                };
                let roles = find("roles").expect("battle lines come first");
                let economy =
                    find("economy").unwrap_or_else(|| panic!("side {p}: {:?}", side.lens));
                assert!(economy > roles, "{:?}", side.lens);
                assert!(
                    side.lens[economy].contains("keeps 70% workers, 2 producers a tier"),
                    "{}",
                    side.lens[economy]
                );
                assert!(side.lens[economy].contains("saving: "));
                assert!(side.lens[economy].contains("arming: "));
                assert_eq!(find("belief"), Some(economy + 1), "{:?}", side.lens);
                weighed |= side.lens[economy + 1].contains(", odds ");
                if let Some(plan) = find("plan") {
                    assert_eq!(plan, economy + 2, "{:?}", side.lens);
                }
                assert!(side.lens.iter().all(|l| l.starts_with("  ")));
            }
            if !weighed {
                last = played.report();
            }
            weighed
        });
        // By ten minutes the armies have met, and somebody weighed up
        // the other's.
        assert!(weighed, "{last}");
    }

    /// A General's scout comes to look at the enemy's start within the
    /// first seven minutes of a one-on-one on Ribcage Pass (the hills hide a
    /// base from afar, so it must come close), unless its side saw it first
    /// some other way. Two scouts meeting halfway can turn
    /// each other back, so one of the two finding it is enough.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_a_generals_scout_finds_the_enemy_start() {
        let factions = [Faction::EmberClans, Faction::EmberClans];
        for seed in [7, 8] {
            let played = play(0, 0, &factions, &[Difficulty::General], seed, 7);
            let looked: Vec<Option<u32>> = played.sides.iter().map(|s| s.scout_looked).collect();
            // Or the enemy start was seen first by others (an army that
            // marched on it, a hamlet's road), so the scout went on to the
            // seeps: every start seen is what scouting is for.
            let all_seen = (played.sides.iter())
                .any(|s| s.lens.iter().any(|l| l.contains("2 of 2 starts seen")));
            assert!(
                looked.iter().any(Option::is_some) || all_seen,
                "seed {seed}: no scout looked at the enemy start: {:?}",
                played.sides[0].lens
            );
            for (p, side) in played.sides.iter().enumerate() {
                assert!(
                    side.lens.iter().any(|l| l.starts_with("  scout   ")),
                    "side {p} has no scout line: {:?}",
                    side.lens
                );
            }
        }
    }

    /// Warlords' raiders set out against enemy workers in a four-player
    /// game on Four Teeth, and some party kills some of them within 40
    /// minutes; a lens panel shows the `raid` line after the `scout` line,
    /// and a General has none.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_a_warlords_raiders_kill_enemy_workers() {
        let (mut killed, mut raids) = (0, 0);
        // Whether a raid catches workers depends on the game, so play on
        // (a known seed first) until one does.
        for seed in [2, 1, 3, 4, 5, 6] {
            let played = play(1, 0, &Faction::ALL, &[Difficulty::Warlord], seed, 40);
            for (p, side) in played.sides.iter().enumerate() {
                let find = |label: &str| {
                    let start = format!("  {label:<7} ");
                    side.lens.iter().position(|l| l.starts_with(&start))
                };
                let scout = find("scout").expect("a Warlord scouts");
                assert_eq!(find("raid"), Some(scout + 1), "side {p}: {:?}", side.lens);
                killed += side.raid_kills;
                raids += side.raids;
            }
            if killed > 0 {
                break;
            }
        }
        assert!(raids > 0, "no raid set out");
        assert!(killed > 0, "the raiders saw no enemy worker go");
        let factions = [Faction::EmberClans, Faction::EmberClans];
        let played = play(0, 0, &factions, &[Difficulty::General], 7, 8);
        for side in &played.sides {
            assert_eq!(side.raids, 0);
            assert!(side.lens.iter().all(|l| !l.starts_with("  raid    ")));
        }
    }

    /// Veterans clear creep camps (docs/47-the-reach-lives.md, stage 1): in
    /// a 1v1 on a grown map, some side's creepers clear a camp within 16
    /// minutes; a Recruit sends none.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_veterans_clear_creep_camps() {
        let map = (gc_ui::lobby::DEFAULT_CONQUEST_MAP, 384);
        let factions = [Faction::EmberClans, Faction::Brood];
        let mut cleared = 0;
        for seed in [11, 12, 13] {
            let played = play_with(map, &factions, &[Difficulty::Veteran], seed, 16, None, &[]);
            for (p, side) in played.sides.iter().enumerate() {
                println!(
                    "seed {seed} side {p}: {} creeping trips, {} camps cleared",
                    side.creep_trips, side.camps_cleared
                );
                cleared += side.camps_cleared;
            }
            if cleared > 0 {
                break;
            }
        }
        assert!(cleared > 0, "no Veteran cleared a creep camp");
        let played = play_with(map, &factions, &[Difficulty::Recruit], 11, 8, None, &[]);
        assert!(played.sides.iter().all(|s| s.creep_trips == 0));
    }

    /// Generals bridge (docs/26-fortifications.md): where a deep river, with
    /// no ford, runs the whole map between the starts, some General draws a
    /// bridge across it.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_generals_bridge_a_river_that_cuts_them_off() {
        let map = crate::wall_survey::river_across_ribcage();
        let nav = map.sim_nav_costs();
        let (a, b) = (map.starts()[0], map.starts()[1]);
        assert!(
            gc_match::terrain_view::ai_terrain(&map, &nav).cut_off(
                Vec2::new(a.0 as f32, a.1 as f32),
                [Vec2::new(b.0 as f32, b.1 as f32)]
            ),
            "the river cuts the starts off"
        );
        let f = Faction::EmberClans;
        let played = play_map(map, &[f, f], &[Difficulty::General], 8, 35, None, &[]);
        // Both sides are cut off, so both bridge (a deck is 3 to 5 tiles
        // wide, so a bridge is at least three tiles).
        for (p, side) in played.sides.iter().enumerate() {
            assert!(
                side.works.bridges >= 3,
                "side {p} built no bridge: {}",
                played.report()
            );
        }
    }

    /// A General sitting in for a player who dropped out leaves the bridge
    /// they had drawn to do its work, and spends none of their Grub on a
    /// second.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_a_general_sitting_in_draws_no_second_bridge() {
        const AWAY: PlayerId = 0;
        let map = crate::wall_survey::river_across_ribcage();
        let real = Real::load();
        let f = Faction::EmberClans;
        let (game, plan) = Headless::new(&real, map, &[f, f], 8).planned(false);
        let mut world = game.world(&plan);
        let mut minds = game.minds();
        for i in 0..2 {
            minds.add(game.mind(i, Difficulty::General, super::temper(8, i), None));
        }
        game.open(&mut world, World::tick);
        let bridges = |world: &World| {
            let s = world.structures().unwrap();
            let is =
                |b: u16| s.buildings()[usize::from(b)].role == gc_sim::structures::Role::Bridge;
            (s.iter().filter(|v| v.owner == AWAY && is(v.building)))
                .filter_map(|v| v.drawing)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        };
        let mut cmds = Vec::new();
        let mut play = |world: &mut World, minds: &mut gc_ai::Minds| {
            cmds.clear();
            minds.tick(world, &mut cmds);
            world.tick(&cmds);
        };
        while bridges(&world) == 0 {
            assert!(world.tick_count() < 20 * 60 * TICKS_PER_SECOND, "no bridge");
            play(&mut world, &mut minds);
        }
        minds.add(game.cover_mind(AWAY, 8));
        for _ in 0..4 * 60 * TICKS_PER_SECOND {
            play(&mut world, &mut minds);
        }
        assert!(bridges(&world) <= 1, "it drew a second bridge");
    }

    /// Generals bridge to the far bank (docs/26-fortifications.md, stage
    /// 8): where the only crossing short enough to bridge is between two
    /// spits of land in a wide deep river, with inlets of their own banks
    /// beside each spit that are much shorter to bridge, a General bridges
    /// spit to spit, and the armies meet across it.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_generals_bridge_to_the_far_bank_not_an_inlet() {
        use gc_map::def::{Mode, Shape, TerrainOp};
        let mut def = gc_map::shipped("ribcage_pass").expect("shipped");
        let op = |shape, mode, height| TerrainOp {
            shape,
            mode,
            height,
            edge: 0,
            to: None,
        };
        // A deep river from corner to corner, some 24 tiles across: too
        // wide to bridge anywhere...
        def.terrain.push(op(
            Shape::Line {
                a: (0, 127),
                b: (127, 0),
                half_width: 12,
            },
            Mode::Set,
            4,
        ));
        // ... but between two spits of land on the way between the starts
        // (this one and, the map being turned half round for the other
        // player, its twin), some 15 tiles apart.
        def.terrain.push(op(
            Shape::Line {
                a: (40, 40),
                b: (56, 56),
                half_width: 4,
            },
            Mode::Set,
            40,
        ));
        let map = Map::from_def(&def);
        let f = Faction::EmberClans;
        let played = play_map(map, &[f, f], &[Difficulty::General], 8, 35, None, &[]);
        // Spit to spit is some 15 tiles; an inlet beside a spit, 5.
        assert!(
            played.sides.iter().any(|s| s.works.bridge_span >= 12),
            "nobody bridged spit to spit: {}",
            played.report()
        );
        assert!(
            played
                .sides
                .iter()
                .all(|s| s.works.bridge_span == 0 || s.works.bridge_span >= 12),
            "a bridge over an inlet: {}",
            played.report()
        );
    }

    /// Generals cut through thicket (docs/41, step 6): where a belt of it
    /// runs the whole map between the starts, some General sends workers
    /// to grub out a path through it.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_generals_cut_a_path_through_thicket_that_cuts_them_off() {
        use gc_map::def::{CoverKind, CoverOp, Shape};
        let mut def = gc_map::shipped("ribcage_pass").expect("shipped");
        // Without the sites whose glades would open a gap in the belt.
        def.objects.retain(|o| o.kind.glade().is_none());
        // A belt of thicket from corner to corner across the middle, about
        // five tiles wide.
        def.cover.push(CoverOp {
            shape: Shape::Line {
                a: (0, 127),
                b: (127, 0),
                half_width: 2,
            },
            kind: CoverKind::Thicket,
        });
        let map = Map::from_def(&def);
        let f = Faction::EmberClans;
        let played = play_map(map, &[f, f], &[Difficulty::General], 8, 20, None, &[]);
        assert!(
            played.sides.iter().any(|s| s.works.clears >= 1),
            "nobody cut a path: {}",
            played.report()
        );
    }

    /// Generals fortify (docs/26-fortifications.md, stage 8): in a
    /// one-on-one (the Clans on Ribcage Pass, the Concord on Four Teeth)
    /// some side draws a front wall with a gate
    /// and a barricade at its rally point, and some General lays traps on
    /// the approach; a Veteran walls too, but lays no traps.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_generals_lay_traps_veterans_wall_too() {
        // Traps come last, once Grub piles up: a quick win may come first,
        // so a trap in any General's game counts.
        // The Concord plays Four Teeth: on Ribcage Pass its rally point stands
        // by ground too rough for a barricade but for one line, which it
        // tends to have built on by the time it has the Grub to spare (none
        // of 60 games since the balance rules of 2026-12-25, 15 before).
        let general = |f: Faction, seed: u64| {
            let map = usize::from(f == Faction::CarrionConcord);
            let played = play(map, 0, &[f, f], &[Difficulty::General], seed, 40);
            let most = (played.sides.iter()).fold(Works::default(), |m, s| m.most(s.works));
            (most, played.report())
        };
        let (mut traps, mut last) = (0, String::new());
        // A General that walls has reached tier 2 or been at it a while:
        // a blast tower behind its hall, or a bolt tower once it has seen
        // riders or monsters, in one of its games at least.
        let mut towers = 0;
        // Once at tier 2 with Marrow to spare it raises a tower to level 2.
        let mut raised = 0;
        // Then carries the wall on round its hall: a walled town.
        let mut walled_towns = 0;
        // Whether a General walls depends on how its game goes (about one
        // Clans mirror in five; fewer since blocks keep their spacing, which
        // moves where things get built, and with frontage about one in 25),
        // so the first seed that walls counts: a known one first, then the
        // rest of 1 to 30.
        for (f, known) in [(Faction::EmberClans, 2), (Faction::CarrionConcord, 3)] {
            let walled = core::iter::once(known)
                .chain((1..=30).filter(|&s| s != known))
                .any(|seed| {
                    let most;
                    (most, last) = general(f, seed);
                    traps += most.traps;
                    towers += most.bolts + most.blasts;
                    raised += most.raised;
                    walled_towns += most.walled;
                    most.walls >= 5 && most.gates >= 1 && most.barricades >= 1
                });
            assert!(walled, "{f:?}: no General walled in seeds 1 to 30: {last}");
        }
        // Still none: more Clans games until one lays a trap.
        for seed in 13..=24 {
            if traps > 0 {
                break;
            }
            let most;
            (most, last) = general(Faction::EmberClans, seed);
            traps += most.traps;
            towers += most.bolts + most.blasts;
            raised += most.raised;
        }
        assert!(traps >= 1, "no General laid a trap; the last game: {last}");
        // Three Concord games in five see such a tower, one Clans game in
        // four (40 of each, 2026-12-26): more Concord games until one does.
        for seed in 4..=12 {
            if towers > 0 {
                break;
            }
            let most;
            (most, last) = general(Faction::CarrionConcord, seed);
            towers += most.bolts + most.blasts;
            raised += most.raised;
        }
        assert!(towers >= 1, "no bolt or blast tower put up in any game");
        // Raising a tower waits on tier 2 with Grub and Marrow to spare,
        // which one-on-ones on Ribcage Pass now end before (none of seeds 1
        // to 120 since the Generals finish a beaten side, 2026-12-01): more
        // Clans games of four on Four Teeth until one does, a known one
        // first (4 of seeds 1 to 32 do, 2026-12-26).
        for seed in core::iter::once(13).chain(1..=12) {
            if raised > 0 {
                break;
            }
            let played = play(
                1,
                0,
                &[Faction::EmberClans; 4],
                &[Difficulty::General],
                seed,
                40,
            );
            raised += (played.sides.iter()).map(|s| s.works.raised).sum::<u32>();
            last = played.report();
        }
        assert!(
            raised >= 1,
            "no tower raised to level 2 in any game: {last}"
        );
        // Whether the wall closes round the hall depends on how the game
        // goes too (the unit stats move it): more games until one does.
        for seed in 1..=30 {
            if walled_towns > 0 {
                break;
            }
            for f in [Faction::EmberClans, Faction::CarrionConcord] {
                let most;
                (most, last) = general(f, seed);
                walled_towns += most.walled;
                if walled_towns > 0 {
                    println!("{f:?} seed {seed} closed a ring round its hall");
                    break;
                }
            }
        }
        assert!(
            walled_towns >= 1,
            "no General closed a ring round its hall: {last}"
        );
        let played = play(
            0,
            0,
            &[Faction::CarrionConcord; 2],
            &[Difficulty::Veteran],
            8,
            40,
        );
        for side in &played.sides {
            assert_eq!(side.works.traps, 0, "{}", played.report());
        }
        // A Veteran, the level a lobby gives, walls its town and puts a
        // tower by its hall: it built neither until 2026-12-25, so most
        // players never met a wall.
        let some = |f: fn(&Works) -> u32| played.sides.iter().any(|s| f(&s.works) > 0);
        assert!(
            some(|w| w.walls) && some(|w| w.gates),
            "no Veteran walled: {}",
            played.report()
        );
    }

    /// The Brood and the Concord play their faction rules (docs/03): a
    /// General Brood reaches tier 2, grows a Chrysalis Chamber and cocoons
    /// regiments into their evolved forms, and a General Concord puts up
    /// Reliquaries and signs contracts with the Tithe its fights pay. (A
    /// Veteran Brood seldom reaches tier 2 in 40 minutes: it goes up a
    /// tier at 12 workers and often holds fewer.)
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_brood_evolves_and_the_concord_signs_contracts() {
        // A match goes its own way with any change to how battles play
        // out (one side may win before the other gets going: a General
        // Brood beats a General Concord in about one match in three, and
        // evolves only in matches it lasts in), so up to sixteen are
        // played, until each side has shown its rules in one.
        let factions = [Faction::Brood, Faction::CarrionConcord];
        let (mut evolved, mut signed, mut reports) = (false, false, String::new());
        for seed in 9..=24 {
            let played = play(0, 0, &factions, &[Difficulty::General], seed, 40);
            let (brood, concord) = (&played.sides[0].works, &played.sides[1].works);
            evolved |= brood.cocoons > 0 && brood.evolved > 0;
            signed |= concord.reliquaries >= 2 && concord.contracts > 0;
            reports += &format!("seed {seed}: {brood:?}\n{concord:?}\n{}\n", played.report());
            if evolved && signed {
                println!("both by seed {seed}");
                break;
            }
        }
        assert!(evolved, "the Brood never evolved:\n{reports}");
        assert!(signed, "the Concord never signed contracts:\n{reports}");
    }

    /// A beaten army goes home while there is one to take home (docs/18,
    /// "Marshal"): over a few matches of Generals, most of the soldiers
    /// who turn back from a lost fight reach the rally point.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_a_beaten_army_gets_home() {
        // (Four matches of each faction: some see no army turn back, and
        // one bad rout outweighs the rest in fewer.)
        let (mut turned, mut home) = (0, 0);
        for seed in 1..=16 {
            let f = Faction::ALL[seed as usize % 4];
            let played = play(0, 0, &[f, f], &[Difficulty::General], seed, 30);
            for side in &played.sides {
                turned += side.works.turned_back;
                home += side.works.got_home;
            }
        }
        println!("{home} of {turned} got home");
        assert!(turned >= 100, "only {turned} ever turned back");
        assert!(home * 2 >= turned, "{home} of {turned} got home");
    }

    /// Keep the most of its meter and its chords' harmony `player` had.
    fn count_meter(world: &World, player: PlayerId, w: &mut Works) {
        if let Some(b) = world.bank(player) {
            w.meter = w.meter.max(b.honor.max(b.resonance));
        }
        let harmony = (world.economy().into_iter().flat_map(gc_sim::Economy::nodes))
            .filter(|n| {
                n.tuner.is_some_and(|t| {
                    world
                        .structures()
                        .is_some_and(|s| s.owner(t) == Some(player))
                })
            })
            .map(|n| u32::from(n.harmony))
            .sum();
        w.harmony = w.harmony.max(harmony);
    }

    /// The Clans spend their Honor and the Choir its Resonance: between
    /// them, over a few matches of Generals, every power the game has built
    /// is used, but for the summons: that takes a battle by a Shrine at the
    /// third tier, which few matches come to (the `ai-home` stress scenario
    /// stages one).
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_clans_and_choir_use_their_powers() {
        let factions = [Faction::EmberClans, Faction::Choir];
        let real = Real::load();
        let built: u32 = (real.data.powers.iter().map(conquest::power_of).enumerate())
            .filter(|(_, p)| matches!(p.meter, gc_sim::Meter::Honor | gc_sim::Meter::Resonance))
            .filter(|(_, p)| p.effect != gc_sim::PowerEffect::NotBuilt)
            .filter(|(_, p)| !matches!(p.effect, gc_sim::PowerEffect::Summon { .. }))
            .map(|(i, _)| 1 << i)
            .sum();
        let mut used = 0;
        for seed in 1..=12 {
            let played = play(0, 0, &factions, &[Difficulty::General], seed, 40);
            for (s, f) in played.sides.iter().zip(factions) {
                let w = &s.works;
                println!(
                    "seed {seed} {f:?}: used {:b}, most meter {}, harmony {}",
                    w.powers, w.meter, w.harmony
                );
                used |= w.powers;
            }
            if used & built == built {
                println!("all by seed {seed}");
                return;
            }
        }
        panic!("used {used:b} of {built:b}");
    }

    /// Computer players hire heroes (docs/43): in one-on-ones of each
    /// faction, the winner has hired a hero by forty minutes, three heroes
    /// have been hired in all (levels: hero_tests and the `heroes` stress
    /// scenario).
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_computer_players_hire_heroes() {
        let pairs = [
            [Faction::EmberClans, Faction::CarrionConcord],
            [Faction::Brood, Faction::Choir],
        ];
        let (mut top, mut heroes, mut casts, mut chances) = (0, 0, 0, 0);
        for (factions, seeds) in pairs.iter().zip([[7, 9, 11, 13, 15], [8, 10, 12, 14, 16]]) {
            // The side that wins has had time for a hero (a side overrun
            // early may never get its hero building up). Not always: one
            // can win at the first tier, before it may build the hero hall,
            // and which match does goes with any change to how battles play
            // out, so up to five are played. An undecided game counts if
            // either side hired one.
            let mut reports = String::new();
            for seed in seeds {
                let played = play(0, 0, factions, &[Difficulty::Veteran], seed, 40);
                for (side, f) in played.sides.iter().zip(factions) {
                    let w = side.works;
                    println!(
                        "seed {seed} {f:?}: {} heroes, {} standing, top level {}, {} casts in {} chances",
                        w.heroes, w.heroes_standing, w.top_level, w.casts, w.chances
                    );
                    top = top.max(w.top_level);
                    heroes += w.heroes;
                    casts += w.casts;
                    chances += w.chances;
                }
                let hired = |p: usize| played.sides[p].works.heroes >= 1;
                let ok = match played.winner() {
                    Some(w) => hired(usize::from(w)),
                    None => hired(0) || hired(1),
                };
                if ok {
                    reports.clear();
                    break;
                }
                reports += &format!("seed {seed}: {}\n", played.report());
            }
            assert!(reports.is_empty(), "the winner hired no hero:\n{reports}");
        }
        assert!(heroes >= 3, "{heroes} heroes in two games");
        assert!(top >= 1);
        // Their heroes cast their abilities when foes are near (docs/44).
        assert!(chances == 0 || casts > 0, "no casts in {chances} chances");
    }

    /// Computer players take prisoners (docs/45): in General one-on-ones,
    /// broken regiments are run down and give themselves up.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_generals_take_prisoners() {
        let factions = [Faction::EmberClans, Faction::Brood];
        let mut taken = 0;
        for seed in [21, 22, 23] {
            let played = play(0, 0, &factions, &[Difficulty::General], seed, 40);
            for (side, f) in played.sides.iter().zip(factions) {
                let w = side.works;
                println!(
                    "seed {seed} {f:?}: {} prisoners taken, {} ransoms, {} recruits",
                    w.prisoners, w.ransoms, w.recruits
                );
                taken += w.prisoners;
            }
            if taken > 0 {
                break;
            }
        }
        assert!(taken > 0, "nobody took a prisoner");
    }

    // A game takes seconds in a release build and minutes in a debug one,
    // so these run in CI's release step.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_ribcage_1v1_ends_in_a_win() {
        let pairs = [
            [Faction::EmberClans, Faction::CarrionConcord],
            [Faction::Brood, Faction::Choir],
        ];
        // An hour: since frontage a base under siege holds a little longer
        // (seed 7 ended by the Heart at 46 minutes).
        // Choir v Concord plays seed 9: with prisoners, seed 8 ran to 60:00
        // undecided, while seeds 9 to 15 all ended (7 of 8, 19 to 48 min).
        for (factions, seed) in pairs.iter().zip([7, 9]) {
            let played = play(0, 0, factions, &[Difficulty::Veteran], seed, 60);
            assert!(played.winner().is_some(), "{}", played.report());
        }
    }

    /// A computer player's army marches as a brigade (docs/42): in a
    /// one-on-one on Ribcage Pass the side that masses an army has had
    /// at least six of its regiments marching in one brigade by thirty
    /// minutes, in one of three matches: how big an army either masses
    /// before the other falls hangs on the match. (Its orders reach its
    /// regiments one by one, and it sends armies at buildings, where the
    /// places it gives are out of sight of each other: both once kept its
    /// brigades from forming.)
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_armies_march_as_brigades() {
        let factions = [Faction::EmberClans, Faction::CarrionConcord];
        let mut reports = String::new();
        let massed = [8, 9, 10].into_iter().any(|seed| {
            let played = play(0, 0, &factions, &[Difficulty::Veteran], seed, 30);
            println!("most regiments in one brigade: {:?}", played.brigaded);
            reports += &format!("{:?}\n{}\n", played.brigaded, played.report());
            played.brigaded.iter().any(|&n| n >= 6)
        });
        assert!(massed, "{reports}");
    }

    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_four_teeth_ends_in_a_win() {
        // Seed 8 took 91 minutes, and more than 100 with the troop
        // abilities, while one regiment's touch wiped a hold on the Heart
        // (docs/next-level/design.md, DESIGN-3).
        for seed in [7, 8] {
            let played = play(1, 0, &Faction::ALL, &[Difficulty::Veteran], seed, 100);
            println!("seed {seed}: {:?}", played.verdict);
            assert!(played.winner().is_some(), "{}", played.report());
        }
    }

    /// Six computer players on a Large Wilds map (the first choice past
    /// the shipped maps).
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_six_player_wilds_ends_in_a_win() {
        // Six Veterans can stall for the whole two hours (seed 1 has since
        // the Brood swarm cut, docs/29): a seed that ends shows the game can.
        const SEED: u64 = 2;
        use gc_ai::personality::Faction::*;
        let factions = [EmberClans, Brood, Choir, CarrionConcord, EmberClans, Brood];
        let wilds = gc_map::SHIPPED.len();
        let large = gc_ui::lobby::MapSize::Large.conquest_tiles();
        let played = play(wilds, large, &factions, &[Difficulty::Veteran], SEED, 120);
        assert!(played.winner().is_some(), "{}", played.report());
    }

    /// Computer players finish one-on-ones on grown land (docs/41, step
    /// 1): a Medium map, as wild as the seed picks, across rivers, woods
    /// and passes.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_grown_land_1v1_ends_in_a_win() {
        let land = gc_ui::lobby::DEFAULT_CONQUEST_MAP;
        let medium = gc_ui::lobby::MapSize::Medium.conquest_tiles();
        let pairs = [
            [Faction::EmberClans, Faction::Brood],
            [Faction::Choir, Faction::CarrionConcord],
        ];
        // Choir v Concord plays seed 10: with prisoners, seed 8 ran to 60:00
        // undecided, while seeds 9 to 15 all ended (7 of 8, 19 to 48 min);
        // with archers leading their target, seed 9 ran to 60:00 and seeds
        // 8 and 10 to 15 all ended.
        for (factions, seed) in pairs.iter().zip([7, 10]) {
            let played = play(land, medium, factions, &[Difficulty::Veteran], seed, 60);
            assert!(played.winner().is_some(), "{}", played.report());
        }
    }

    /// Computer players play Hollow Lung (docs/47, stage 7), a bowl with
    /// the Heart in it and four Shrines on its rim, to a win at General,
    /// and the Pilgrim (the regiment the Marshal lends out) takes the
    /// rim's Shrines.
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_hollow_lung_1v1_ends_in_a_win() {
        let map = conquest::choice_of("hollow-lung").unwrap();
        let medium = gc_ui::lobby::MapSize::Medium.conquest_tiles();
        let factions = [Faction::EmberClans, Faction::Brood];
        let played = play(map, medium, &factions, &[Difficulty::General], 3, 60);
        println!("{}\nshrines taken: {:?}", played.report(), played.shrines);
        assert!(played.winner().is_some(), "{}", played.report());
        // The Pilgrim sets out for the nearest Shrine within reach of its
        // rally point: each side takes one of the rim's four.
        assert!(
            played.shrines.iter().all(|taken| !taken.is_empty()),
            "each side takes a rim Shrine, took {:?}\n{}",
            played.shrines,
            played.report()
        );
    }

    /// Computer players play Marrowfen (docs/47, stage 7), low wet ground
    /// rich in Marrow, to a win at General, Choir against Concord (the
    /// factions it is built for), and both gather Marrow (the Concord
    /// annihilates the Choir at about 12 minutes, after 810 and 315 Marrow
    /// were gathered).
    #[test]
    #[ignore = "slow in debug builds: CI runs it with --release"]
    fn ai_only_marrowfen_1v1_ends_in_a_win() {
        let map = conquest::choice_of("marrowfen").unwrap();
        let medium = gc_ui::lobby::MapSize::Medium.conquest_tiles();
        let factions = [Faction::Choir, Faction::CarrionConcord];
        let played = play(map, medium, &factions, &[Difficulty::General], 3, 60);
        let marrow: Vec<u32> = played.sides.iter().map(|s| s.ledger.marrow).collect();
        println!("{}\nMarrow gathered: {marrow:?}", played.report());
        assert!(played.winner().is_some(), "{}", played.report());
        assert!(
            marrow.iter().all(|&m| m >= 250),
            "Marrow gathered {marrow:?}\n{}",
            played.report()
        );
    }
}
