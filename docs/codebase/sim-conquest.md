# Map: the Conquest half of the simulation (`sim-conquest`)

Read at main 4827c14 (2026-12-21). Paths are under `crates/gc_sim/src/` unless they say otherwise.
Start with `conquest.rs` (`Conquest::update`) and `tick.rs` and `apply.rs` (`World::tick`, `World::apply`); everything
else hangs off those three functions.

## 1. The shape of it

- `World` (lib.rs) owns every piece of match state. A Field Battle is a `World` with `conquest: None`.
  A Conquest match has `World::conquest: Option<Conquest>` set once by `World::conquest(&ConquestSetup)`
  before the first tick. A Siege is a Conquest match with `World::siege: Option<Siege>` set as well.
- The simulation knows no faction. The word appears only in comments and in hero `Kit` names. All faction
  behaviour is data: `ConquestUnit` traits, `BuildingStats::flags`, `PowerStats`, `Meter` per party.
- Two kinds of index. `RegimentHandle` and `StructureHandle` are slot plus generation; always `resolve`
  one kept across ticks. A bare `usize` slot is good only inside the function that got it.
- Capacities in a Conquest match: 1,536 regiments, `ConquestSetup::STRUCTURES` = 2,048 building slots,
  8 parties (0 to 5 players, `TITAN_SPAWN` = 6, `GRUBFOLK` = 7).

### Who owns what

| State | Owner | Notes |
|---|---|---|
| Buildings, walls, gates, veins, power, larvae, chords, traps, towers' reload | `Conquest::structures: Structures` | struct of arrays by slot; methods are spread over about 15 files |
| Grub, Marrow, nodes, workers' steps, caravans | `Conquest::economy: Economy` | `economy.rs`, `economy/trade.rs` |
| Training queues, evolving | `Conquest::production` | |
| Powers table, cooldowns, running effects | `Conquest::powers` | |
| Honor, Tithe and graves | `Conquest::honor`, `Conquest::tithe` | Resonance lives in `Structures` with the chords |
| Regiments on walls, docks | `Conquest::manning` | `Hold` per regiment |
| Clearing jobs, planned walls, stake planting | `Conquest::clearing`, `blueprints`, `planting` | |
| Camps, hamlets, sites, companies, titan, shrines, gut fog | fields on `World`, not on `Conquest` | because creeps also fight in tests without a Conquest |
| Conquest traits per unit type | `Conquest::units` and `World::roster` (the same table twice) | `roster` is there when `conquest` is borrowed or absent |
| Ground, rivers, fires, sky | `World::terrain`, `flood` (holds `Rivers`), `fires`, `sky` | in Field Battles too |

## 2. One tick

`World::tick` runs in this order. Order is part of the rules: moving a line changes hashes.

1. Summons that have run out go; steering prunes; this tick's commands are applied in the order sent
   (`apply`); `Conquest::release_held` brings down any regiment on a wall that was given another order;
   `advance_orders` moves queues and attack-moves on.
2. Sky; then on each whole second ground soak, rivers and seasons.
3. Combat's before-move, steering, brigades, route planning, movement, bodies.
4. Fires burn; river fronts strike; combat's after-move; rubble settles.
5. Hero abilities; towers (`Conquest::towers`); kindling.
6. **`Conquest::update`**: `structures.update` (sieges, builders, upgrades, growing) → `link_veins` →
   `regrow` → `wither` → `link_power` → `work_gates` → `man_walls` → `fling_corpses` →
   `mend_by_the_dead` → `charge_resonance` → `grow_larvae` → `economy.update` → `production.update` →
   `research.update` → `wear_haste`.
7. Every 2 s `survey_towns`; cocoons open; each second mending in towns, reinforcement, crumbling, drowning.
8. Falling buildings: rubble, battering, sunk bridges, `settle_decks`, `settle_ramps`, stakes, planting,
   traps, cleared land, plans.
9. Tithe collection, hero experience, late abilities.
10. The living world: `tend_camps`, `tend_hamlets`, `tend_sites`, `tend_companies`, `tend_titan`,
    `tend_shrines`, `tend_siege`, gut fog.
11. Trained regiments stand up; powers wear off; generals, morale, prisoners, the shattered leave, honor.
12. Vision, events, `tick += 1`, then `judge` (verdict).

A building that falls in step 6 is still seen by the rest of step 6 through handles that no longer resolve.
Lists filled by `link_veins` and `link_power` are of this tick; anything read before step 6 (towers, combat)
sees last tick's.

## 3. Modules

### Buildings and bases
- `structures.rs`: `Structures`, `BuildingStats`, `Role`, `Armour`, `Breaker` (what a blow is worth against
  which armour), siege jobs (`Work`), building, repair, upgrades, damage, falling. Flag bits are here.
- `conquest.rs`: `ConquestSetup`, `ConquestUnit`, `Conquest`, placing rules, `bank`, supply, refunds.
- `production.rs`: queues, rally, train times by tempo; `evolve.rs`: Brood cocoons; `reinforce.rs`: refilling.
- `larvae.rs`, `veins.rs`: the Brood. `power.rs`, `chords.rs`: the Choir (fields of power, tuners, chords,
  Resonance). `tithe.rs`: graves, Tithe, Reliquaries, crumbling, Raise. `honor.rs`: the Clans.
- `research.rs`: the table of studies, what each party knows and has under way, and the `Lore` packed from it that
  every regiment carries (`Regiments::lore`, set from its owner's each tick; combat, morale, walls and pace read it).
- `powers.rs`: meter powers. `PowerEffect` is the enum, `Powers::use_power` does it. `World::use_power`
  finishes the parts that need the whole world (vision for a summons, Foreclose).

### Fortifications
- `walls.rs`: drawn wall lines, `line_tiles`, `wither` (cut-off living walls). `drawn.rs`: their geometry.
- `gates.rs`: `GateMode`, `Door { own, others }`, `work_gates`. `towers.rs`: targets, focus, shots, quirks.
- `manning.rs`: `Hold` with `Phase::{Going, Climbing, Holding}`, ladders, docks of siege towers,
  `come_down`, `fall`. A regiment up there has `Regiments::on_wall` set. `manning/along.rs`: fighting
  along a walkway and winching a gate from inside. `manning/withdraw.rs`: `Command::LeaveWall`, a whole
  wall falling back with its gate shut behind the last man.
- `breaches.rs`: `Wear`, the steps a wall tile weakens in, and the gap foot squeeze through.
- `towns.rs`: does a ring of walls and cliffs close round the main building. `twists.rs`: wall quirks.
- `traps.rs`, `fieldworks.rs`: hidden traps, stakes, barricades. `blueprints.rs`: planned walls.
- `bridges.rs`, `ramps.rs`: tiles that open ground. `clearing.rs`: felling and grubbing out.

### Water, sky and fire
- `flood.rs` (fords), `rivers.rs` (stretches of 16 tiles, stores, swell, fronts, flood bands),
  `rivers/dams.rs`, `rivers/low.rs` (beds bared below a dam), `rivers/dikes.rs` (walls and banks that hold a flood),
  `moats.rs` (channels), `ice.rs` (deep rivers frozen), `rivers/debris.rs`, `rivers/debris/piers.rs`, `sky.rs` (weather, day, seasons), `fire.rs`.
- Rivers are weighed once a second, or every tick while a front moves. `threatened` is stamped by change.

### The living world
- `camps.rs`: creep camps, sleep, aggro, leash, Foreclose. `items.rs`: the 12 items, a fixed rules table.
- `hamlets.rs`, `hamlets/hirelings.rs`: garrisons, market, services. `relations.rs`: liking and trust.
- `companies.rs`: mercenary companies. `sites.rs`: caches, scars, caravans, barrows, hermits.
- `shrines.rs`, `titan.rs`, `gut_fog.rs`. `prisoners.rs`: surrender, ransom, recruit, execute.
- Bands on a regiment (`Regiments::band`): hamlets 1 to 16, `CARAVAN_BAND` 17, companies after it.

### Siege
- `siege.rs` (`Siege`, holdings, beats, war chest, `siege_allows`), `siege_kit.rs` (engines),
  `council.rs` (the war council's great moves, `Command::Council`),
  `siege_beats.rs` (beacons, hidden ways, dam holdings). Most kit rules apply only in a Siege: the engines
  are given to combat by `World::siege`, so a Clans Battering Ram in plain Conquest is an ordinary Siege-class unit.

### Data
- `data/rosters/<faction>.ron` is the source for buildings, units, heroes, engines and meter powers.
- `tools/gc_bake/src/rosters.rs` parses it, `tools/gc_bake/src/conquest.rs` bakes records,
  `crates/gc_data/src/conquest.rs` defines and validates them, and `crates/gc_game/src/buildings/table.rs`
  (`stats_of`) and `crates/gc_game/src/conquest.rs` (`unit_of`, `power_of`) turn them into sim types.
- `data/creeps.ron` creeps and Grubfolk, `data/units.ron` Field Battle units, `data/guide/*.ron` Guide prose,
  `data/ai/*.ron` openings and minds.

## 4. Invariants

- **Fixed point only.** `Fx`, `FxVec2`, `Angle`. `tests/no_floats.rs` reads the sources.
- **Index order.** No hash maps. Ties go to the lower slot. Sorting must have a total key.
- **Everything that can change the future is hashed.** `World::hash_system` has 15 `SYSTEMS`. A new field on
  `Structures` goes in `hash_structures`; camps, hamlets, sites, companies, titan, shrines, gut fog and siege
  hash under "regiments". Scratch lists rebuilt each tick are not hashed, and must never be read before
  they are rebuilt.
- **Random numbers.** Use the stream that belongs to the system (`streams::WORLD`, `COMBAT`, `SKY`, `TITAN`,
  `GUT_FOG`). Drawing one more number from `WORLD` changes every later draw.
- **No allocation in a tick.** Keep a scratch `Vec` on the owner and `core::mem::take` it. Allocation at order
  time and when a building goes up or falls is tolerated.
- **The walking grid follows the buildings.** Any change of ground goes through `nav.set_built_all`,
  `set_door` or the despawn paths. Batch several in one call: razing one building at a time cost 100 ms.
- **Copies on write.** Sides' grids share cells in runs of 4,096. Touch only cells that change.
- **`power_stamp`, `terrain.changes()`, `threatened`** are change stamps read outside the sim. Bump them only
  on a real change, or the renderer rebuilds every tick.

### What to bump

| You changed | Bump | And |
|---|---|---|
| How any match plays out | `SIM_VERSION` with `scripts/rules-bump.py` | re-bless `replays/` in the same PR |
| A `Command` | `PROTOCOL` (gc_net `proto.rs`), `FORMAT` (gc_replay `lib.rs`) | both codecs, and a golden that gives it |
| A building record | `BUILDING_SCHEMA` | rebake packs |
| A Conquest unit record | `CONQUEST_UNIT_SCHEMA` | rebake |
| A power record | `POWER_SCHEMA` | rebake |
| A Field Battle unit record | `UNIT_SCHEMA` | rebake |
| Roster numbers only | nothing in code | rebake, docs/17 or docs/21 tables (a test compares), balance run |

The wire codec (`gc_net/src/wire.rs`) and the replay codec (`gc_replay/src/codec.rs`) are separate on purpose.
Replay tags are never reused, because old replays must load.

## 5. Where to make common changes

- **A building that uses existing traits:** an entry in the faction's roster, an entry in `data/guide/<faction>.ron`
  (a test fails without it), a model, the table in `docs/21-buildings.md`, a rebake.
- **A new building behaviour:** a field on `BuildingStats` or a flag. All 16 bits of `flags` are named; only
  `ANTI_AIR` is read by nothing. Prefer a small enum field (as `WallTwist` and `Trap` do) to widening the flags.
- **A new `Role`:** expect 12 to 18 files. Search for `Role::Dam` to see them all.
- **A unit trait:** `ConquestUnit` (Conquest only) or `UnitStats` (both modes, hashed, golden tests set it by
  hand). Then gc_data, gc_bake, `unit_of`. Unit abilities in the rosters are text only today (see the findings).
- **A meter power:** `PowerEffect` and its `reach`, `lasts`, `sanitized`, hash tag and `use_power` arm in
  `powers.rs`; `POWER_*` in gc_data; gc_bake; `power_of` and `faction_powers.rs` in gc_game; both codecs if
  the target is new; `gc_ai/src/conquest/steward/meters.rs` if computer players should use it.
- **A hero ability:** `abilities.rs`, by `Kit` and slot. They are Rust rules, not data, on purpose (docs/47).
- **An item, a hire, a company, a deed:** the fixed tables in `items.rs`, `hamlets/hirelings.rs`,
  `companies.rs`, `relations.rs`.
- **A living-world place:** follow `shrines.rs`; it is the smallest complete example (setup, tend each second,
  hash, view, events).
- **A new command:** the enum in command.rs and `apply` in apply.rs, `siege_allows` in siege.rs, wire, replay codec, a golden,
  the UI, the AI.

## 6. Gotchas that cost time

- `Regiments::halt` clears the march and the target. It does not clear the plan (queue and attack-move);
  `Regiments::fresh` does. A regiment that changes hands needs both. `company_hands` does it properly.
- `Regiments::place` moves a regiment and halts it. It knows nothing of walls: a regiment with a `Hold` must
  come down first.
- `release_held` runs once, right after the commands, so that every kind of order brings a regiment down
  without each order knowing about walls. It reads the regiment's state, not the command, so an order that
  leaves no target, no job and no fight behind it is not seen.
- `stop_work` drops siege, building and gathering jobs. It does not touch manning.
- A drawn wall is one building a tile. A long wall is up to 96 slots, and rules "per building" run per tile.
- `powered` is worked out on the spot from all fields; it is not cached. Same for `rooted` on veins.
- `Structures::struck`, `fallen`, `sunk`, `climbed`, `sprung` are lists for one tick. Read them after
  `structures.update` and before they are cleared.
- Vision has to be told (`vision.start`) when a regiment appears, teleports or changes owner, or it stays
  blind until its next turn (every 4 ticks) and keeps the old owner's sight.
- A camp spent serving a master (Foreclose) drops nothing. A camp not yet cleared blocks building near it
  through `Conquest::guarded`.
- Trap triggers and stakes read movement of this tick, so they come after movement and after buildings fall.
- `tend_camps` also mends heroes from items and picks items up. With no camps on the map it returns first.
- `Regiments::on_wall` regiments never meet ground troops in melee and routing ignores them.
- Undead are `morale: 0`. Any new morale rule must skip them.

## 7. Tests and what they guard

| Guard | Where |
|---|---|
| Rules of one system on a small world | `crates/gc_sim/tests/*.rs` (structures, economy, power, veins, larvae, chords, gates, walls, manning, towers, twists, traps, fieldworks, towns, caravans, honor, powers, dams, debris, seasons and others) |
| Things that need private state | `*_tests.rs` in `src/` (camps, hamlets, heroes, abilities, prisoners, siege, titan, factions) |
| Same input, same hash | `tests/determinism.rs`, `replays/*.gcr` with `gc_replay/tests/goldens.rs` |
| Every command kind in a golden | `the_goldens_cover_every_kind_of_command` |
| No floats, no allocation | `tests/no_floats.rs`; `tests/no_alloc_in_tick.rs` (Field Battle drill only) |
| Rosters against docs/17 and docs/21, bake limits | `tools/gc_bake/tests/rosters.rs`, `conquest_tables.rs` |
| Guide text complete, no unknown names | `guide_data` tests in gc_game |
| Real matches in small, with checks | `crates/gc_game/src/stress/*.rs` (`STRESS=name scripts/pre-pr-check.sh --quick`) |
| Tick budget | `tools/gc_bench` (`conquest-6p` has three plain building types and no workers, so it guards the battle and pathing side of Conquest, not the systems here) |
| An hour of six scripted sides | `gc_game/src/conquest_soak.rs` |
| Balance | `.github/workflows/batch.yml`, not per PR |

## 8. Design documents

04 economy, 17 rosters, 21 buildings, 26 fortifications, 32 changing land, 38 waterways, 39 water engine,
45 prisoners, 47 the living world, 48 Siege. `docs/quick-reference.md` has the numbers as built and a "Not built yet"
list. Where a doc and the code disagree the code is the authority. Known drift is in the findings file.

## 9. Built and not built, in one place

- Built: four faction economies, tiers 1 to 3, walls to level 3, manning, towns, traps, blueprints, bridges,
  dams, Brood evolutions, 10 meter powers, 24 hero abilities, items, camps, hamlets, companies, sites,
  Shrines, Titan Events, Gut Fog, prisoners, Siege, research, Omens, Pleas, who beats whom, fallen standards.
- Text only: nine regiment abilities in the rosters (those without `built: Some(...)`), flying, Silence
  the Chord, trading between allies.
