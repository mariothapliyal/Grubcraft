# Findings: the Conquest half of the simulation (`sim-conquest`)

Read at main 4827c14, 2026-12-21. Nothing was built, run or timed for this audit: tick costs marked
"perf-log" were measured earlier and are quoted from `docs/perf-log.md`; the rest are counts from the code.
Paths are under `crates/` unless they start with another folder. "Sim change" means `SIM_VERSION` goes up and
goldens are re-blessed.

## Top 5

1. **SIM-CONQUEST-1. About 43 of 69 regiment abilities exist only as text.** The Guide lists them as if they work.
   One data-driven effect table would make most of them real.
2. **SIM-CONQUEST-2. There is no research, and two buildings sold for it do nothing.** The Clans' Forge and the
   Choir's Harmonics Lab cost 175 Grub each. Grey them out now; design research on the same effect table.
3. **SIM-CONQUEST-3 and 4. No air layer and no class counters.** Four "flying" regiments walk, and the Guide's
   "Strong against" lines describe multipliers the battle code does not have.
4. **SIM-CONQUEST-5. One gate opening costs a tick of 8.7 ms, up to 21 ms (perf-log).** That is the
   largest spike in this area, against a 5 ms budget.
5. **SIM-CONQUEST-7. Nothing guards Conquest's own tick.** The no-allocation test runs a Field Battle, and the
   CI Conquest benchmark has no workers, walls, power, camps or production in it.

Most urgent bug: **SIM-CONQUEST-6**, Phase Shift on a regiment that is on a wall or climbing one.

---

## Ranked findings

### SIM-CONQUEST-1 · Make the rosters' unit abilities real, through one effect table
- Kind: mechanic (and quality: the Guide promises them)
- Payoff: huge. Every regiment gets the thing that makes it different; today most differ only by numbers.
- Effort: L (days, in waves), Risk: medium. Sim change, and a balance run. Needs the owner's yes, because
  turning on written abilities shifts balance even with no stat edited.
- Confidence: CONFIRMED
- Evidence:
  - The rosters give 43 non-hero, non-engine units 69 abilities. `UnitStats` (gc_sim/src/lib.rs:460-505) and
    `ConquestUnit` (gc_sim/src/conquest.rs:41-120) have no field that could carry them.
  - `tools/gc_bake/src/conquest.rs` takes one thing from an ability block, Formation Discipline. The
    `primitives` lists are parsed (`tools/gc_bake/src/rosters.rs:327`) and never used.
  - The Guide prints every roster ability on the unit's Upgrades tab with no "not built" mark
    (gc_game/src/guide_data.rs:796 `ability_upgrade`, used near :1308).
  - By my reading, not built: **Brood 15** (Swarm Instinct, Hunker, Digest, Mending Ooze, Acid, Tunnel, Ambush,
    Scything Arms, Root, Spines, Spore Bomb, Antennae, Larva Sac, Devour, Terror); **Concord 7** (Audit, Unfeeling,
    Repossess, Dread Light, Interment, Stitched Together, Terror); **Choir 9** (Shatter, Refraction, Sonic Pulse,
    Phase Charge, Glint, Mobile Resonator, Tuning Fork, Sonic Beam, Terror); **Clans 12** (Fire Arrows, Covered Roof
    outside a Siege, Kiai, Ride Down, Parthian Shot, Rocket Salvo, Screaming Fire, Fire Pots, High Watch, Terror, Bound
    Chains, Spirit Flame's burning). Partly built: Pike Wall and Brace (an order any reach unit has), and the
    Battering Ram's "only harms structures", which holds only in a Siege (`set_engines` is called only at
    gc_sim/src/siege.rs:567).
  - Two units have nothing left without theirs. The Brood **Reclaimer** (75 Grub, 2 supply) is Digest plus Mending
    Ooze. The Choir **Conductor** (120 Grub, 60 Marrow, 3 supply) is Mobile Resonator plus Tuning Fork.
  - Known in part: `docs/quick-reference.md:275` names three of them, `docs/17-unit-rosters.md:619-623` proposes the
    ability table, and `docs/10-architecture.md:245` describes it as if it existed. `roadmap-gaps.md` has no row for it.
- Change:
  1. Today: mark unbuilt abilities in the Guide (a `built: false` in the roster ability block, shown as "Planned", as
     the Research card already is at guide_data.rs:1143).
  2. A flat `Effect` record in gc_data: `when` (always, on hit, on charge, on death, aura of N tiles, cast), `who`
     (self, friends, foes, plus class and trait masks), `what` (stat by percent or points, damage against a class,
     damage to buildings, heal or morale a second, splash radius, minimum range, sight, Grub stolen), a duration
     and a cooldown. Each unit record holds a range into the table.
  3. In the sim, fold the always-on parts into a per-player, per-unit stats table when a match starts (and when
     research lands), so the strike loop reads one number and does not walk a list. On-hit parts set one of a few fixed
     status timers on the regiment. Auras run once a second by slot, `(tick + i) % 20`, through combat's grid.
  4. Order of work. First passives on code that exists: Unfeeling, Audit, Scything Arms, Ride Down, Sonic Beam, High Watch,
     Acid, Screaming Fire, Rocket Salvo's splash and minimum range, Repossess, the ram's rules. Then auras: Terror,
     Mending Ooze, Tuning Fork, Dread Light. Then casts: Kiai, Sonic Pulse, Phase Charge, Devour. Last, the ones that
     need their own rules: Tunnel, Mobile Resonator, Refraction, Interment, Bound Chains.
- Note: docs/47:42 says hero abilities, items and deeds are rules tables in Rust on purpose. This proposal leaves them
  there; it is for units, research and, later, powers.
- Verify: a unit test per effect in a two-regiment world; a gc_bake test that every ability is either built or marked
  planned; golden bless; the balance tournament (`BALANCE=1`).

### SIM-CONQUEST-2 · No research exists; the Forge and the Harmonics Lab are sold and do nothing
- Kind: mechanic, with a quick quality fix
- Payoff: huge for the mechanic (mid-game choices, a use for banked Marrow, a way to answer what the enemy builds);
  the quick fix stops new players losing 175 Grub and 50 seconds.
- Effort: S for the quick fix, L for research. Risk: low, then medium. The quick fix is game-side only. Research
  is a sim change, a new command (`PROTOCOL`, replay `FORMAT`) and needs its costs approved.
- Confidence: CONFIRMED
- Evidence:
  - `data/rosters/ember_clans.ron:233-242` Forge, "Researches weapon and armour upgrades."
    `data/rosters/choir.ron:173-183` Harmonics Lab, "Researches upgrades."
  - The build menu shows them: `Table::buildable` (gc_game/src/buildings.rs, just above `expansion`) leaves out only main
    buildings and upgrades.
  - No command, record or state for research exists in gc_sim or gc_data. In the simulation `Role::Tech` is used by
    the Chrysalis Chamber's evolutions (through `unlocked_at`) and nothing else.
  - The game knows: `data/guide/choir.ron` says "Skip it for now; no upgrades are built yet",
    `docs/quick-reference.md:279` and `docs/21-buildings.md:89` say costs are not designed. The build menu does not say it.
  - The Granary's text also promises economy research. The Concord has no Tech building at all.
  - Computer players do not buy them (`Role::Tech` appears in gc_ai only as a raid target, marshal.rs:1606).
- Change:
  - Now: grey both in the build menu with the reason "Nothing to research yet", keeping them for Siege town plans
    (`siege_plan.rs:812` places tier 1 Tech buildings).
  - Then: `Upgrade` records in the rosters (name, building, tier, cost, seconds, requires, effects from
    SIM-CONQUEST-1), a `u64` of finished upgrades per player on `Conquest`, `Command::Research { structure, upgrade }`, one
    slot in `Production`'s queue, and a re-fold of that player's stats table when one lands. A first set of 3 lines of 3
    levels per faction plus one faction choice at tier 3 is enough to matter. The Concord needs a home for it; the
    Guildhall or the Reliquary would do.
- Verify: quick fix by a screenshot of both build menus and a `buildable` test. Research by unit tests (paid once, refunded
  on cancel, lost queue on collapse), a golden that gives the command, and an AI plan that buys it.

### SIM-CONQUEST-3 · There is no air layer: "flying" regiments walk
- Kind: mechanic
- Payoff: huge. Scouting, raids over walls and ridges, and a reason to build anti-air. Four units and four buildings exist
  only for this.
- Effort: L, Risk: high (paths, melee, vision, towers, drawing, AI, Siege). Sim change.
- Confidence: CONFIRMED
- Evidence:
  - `UNIT_FLYING` (gc_data/src/conquest.rs:341) is read only by gc_game `footprints.rs:82` and `clearance.rs:103, 362`.
    The sim never gets it, so War Kite, Drone-Moths, Skyglass and Lantern Wraiths path round cliffs, are stopped by walls
    and are caught by infantry.
  - `UNIT_ANTI_AIR`, `UNIT_CRYSTAL`, `UNIT_SIEGE_ONLY`, `UNIT_FRIENDLY_FIRE`, `UNIT_DIRECT_FIRE`, `UNIT_DETECTOR` and
    `UNIT_TERROR` are baked and read by nothing. The building flag `ANTI_AIR` (gc_sim/src/structures.rs:340) is not read either.
  - Kite Loft, Moth Roost, Skyglass Loom and Lantern Spire train nothing else.
  - The docs disagree: 05-combat.md:280 says they "fly over all terrain and ignore pathing"; 47:33 and 48:224 say there is no
    air layer yet. 02-specification.md:110 has it as a Must for M3 (CMB-8).
- Change: generalise what walls already do. `Regiments::meet` (regiments.rs:1095) says who can reach whom in melee; turn
  `on_wall: bool` into a small `Level { Ground, Wall, Air }`. Then: fliers skip the route planner and walk a straight line
  (cheaper than a ground regiment), have no bodies to push, are hit by melee only from other fliers, are shot only by units and
  towers flagged anti-air, cannot take capture points, and see over cover. Siege needs its own rule, as 48:224 says.
- Verify: tests for crossing a cliff and a wall, for a ground melee unit refusing the target, and for an Anti-air tower firing
  where a plain one does not; a stress scenario with 40 flying regiments; the `launch_maps` stress for stuck units.

### SIM-CONQUEST-4 · The Guide tells players about class counters the battles do not have
- Kind: mechanic, docs
- Payoff: big. The counter system is what tells a player what to train next. Today the advice is partly wrong.
- Effort: M for the rule, plus a balance pass. Risk: medium. Sim change. Needs the owner's yes: it is a designed rule
  (docs/05:311-323, docs/17:618) but it moves every match-up.
- Confidence: CONFIRMED
- Evidence: `class_links` (gc_game/src/guide_data.rs:1234) prints "Strong against" and "Weak against" from
  `data/guide/classes.ron`. That file says "the battle code does not apply all of it yet". In the sim, class is only the baked
  `Breaker` for buildings (gc_game/src/conquest.rs:196-198 to structures.rs:237-246). Mounted regiments do lose to braced points and
  heavy units do hit harder, but through charge, reach, mass and numbers, not through the printed 1.5 and 0.7.
- Change: put `class: u8` on `UnitStats`, bake the table, and apply the percent beside the facing multiplier in combat's
  strike and volley code. To limit the change to feel, start with the pairs that already hold in play (cavalry against ranged, spear
  against cavalry) at half strength. If the owner says no, change the Guide's lines to what the arena measures.
- Verify: the sandbox Field Battle table and the balance tournament before and after; a gc_game test that the Guide and
  the sim read one table.

### SIM-CONQUEST-5 · A gate opening or shutting costs most of a frame
- Kind: performance
- Payoff: big. Removes the worst regular spike in a walled six-player match.
- Effort: M for batching, L for the graph change. Risk: medium. Batching may move routes, so treat it as a sim change.
- Confidence: CONFIRMED for the cost and the path; LIKELY for the gain (needs the `gated-towns` stress timed after each step).
- Evidence:
  - docs/perf-log.md:58, `gated-towns` stress (six walled towns): a gate swing tick is 8.7 ms typically and 17.8 to 21 ms at
    the slowest. The budget for a whole six-player tick is 5 ms.
  - `work_gates` (gc_sim/src/gates.rs:108) calls `swing` for each gate that changed, one at a time; `Nav::set_door`
    (nav_reblock.rs:336) then runs `change` on every grid that sees the gate differently, each with a flood to settle areas.
  - An Auto gate opens for enemies as well while its own side passes, and stays so for `GATE_HOLD` = 2 s, so each passage
    is two swings on every other side's grid. With six sides at war that is up to five grids, twice.
- Change:
  1. Batch: collect the tick's swings and hand `Nav::change` all tiles that open, then all that shut, once per grid. Razing
     already does this (`despawn_all`), which took a base from over 100 ms to 25 to 33 ms.
  2. Take the "open to others" state out of the area graph. Enemies need not plan a long route through a gate that will be
     shut in 2 s. Keep it in the step-time walkable check only, so a pursuer in the gateway still walks in. A swing then
     writes the door's own cells and floods nothing.
- Verify: `STRESS=gated-towns`, comparing the swing tick; `tests/gates.rs` and `tests/gatehouses.rs`; a new test that a regiment
  chasing through an open gate gets in.

### SIM-CONQUEST-6 · Phase Shift leaves a regiment "on the wall" after moving it away
- Kind: bug
- Payoff: medium. A Choir player who shifts wall defenders gets a regiment that melee cannot touch and that snaps back.
- Effort: S, Risk: low. Sim change (no golden shifts a regiment off a wall as far as I could tell, but the rules change).
- Confidence: CONFIRMED by tracing; not run. There is no test for it.
- Evidence:
  - `shift` (gc_sim/src/powers.rs:589-623) checks owner, alive and not broken, then calls `regs.place`, which halts the
    regiment and moves it. `World::use_power` (lib.rs:3461-3466) then calls `stop_work`, which does not touch manning
    (conquest.rs:1091-1101).
  - `release_held` (manning.rs:601-628) brings a `Holding` regiment down only if it has a target, a job, a falling back, a
    reachable melee order or is broken. After a shift it has none, so it stays `on_wall` beside the Resonator.
  - Effects: `Regiments::meet` (regiments.rs:1095) then stops ground melee against it, both ways, and routing ignores it. Its next
    move order calls `come_down` (manning.rs:951), which puts it back at the foot of the old wall.
  - A regiment caught while climbing is worse. Its `Climbing` count goes on (`man_walls`, manning.rs, the `Climbing` arm) and it is
    then lifted onto the wall it had left. On ladders, that is the enemy's wall.
  - The game sends a shift for every selected regiment with no wall check (gc_game/src/faction_powers.rs:241-251, 417).
- Change: give `Conquest` a `leave_wall(r)` that drops the hold, clears `on_wall`, `climber`, `towered` and `loophole`, and
  restores formation and frontage as `come_down` does, without moving it. Call it in `use_power` before `place`.
- Verify: two tests in `tests/powers.rs`: shift a regiment that holds a wall, then order it to move and check that it starts
  from the Resonator and can be struck; shift one that is climbing and check that it stays at the Resonator.

### SIM-CONQUEST-7 · Conquest's own tick has no allocation test and no real benchmark
- Kind: test/CI
- Payoff: big for developers. Every performance change below needs it, and today a slow economy or wall rule passes CI.
- Effort: M, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: `gc_sim/tests/no_alloc_in_tick.rs` builds only `scenario::Drill`, a Field Battle. `conquest_six`
  (tools/gc_bench/src/main.rs:553) sets up three building types with `flags: 0`, `attack: None`, `field: 0`, 512 slots, and no
  units table, nodes, powers, camps, hamlets, companies or shrines. So `link_veins`, `link_power`, `work_gates`, `man_walls`, towers,
  economy, production and all of `tend_*` run empty. It does have a good six-player battle and pathing load.
- Change: a `living-6p` bench built from the real rosters on a grown Large map (the setup code is in `conquest_soak.rs`): six bases
  of 60 to 100 buildings with drawn walls and Auto gates, 20 workers each, power, veins, all living-world systems on. Gate on p99, on
  the worst tick and on instructions. Use the same world in the no-allocation test after a warm-up, counting only ticks with no order,
  no building raised and none lost. A per-phase timer in `Conquest::update`, behind a feature, would show where time goes.
- Verify: put a `Vec::new()` push in `grow_larvae` and see it fail.

### SIM-CONQUEST-8 · Computer players never use the Clans' or the Choir's powers
- Kind: mechanic (AI)
- Payoff: big for solo players. Half the factions play without their signature meter.
- Effort: M, Risk: low. No sim change, but AI goldens and the balance table move.
- Confidence: CONFIRMED
- Evidence: the one `UsePower` in the AI is gc_ai/src/conquest/steward/meters.rs:260, and its `ready` test at :231 keeps only
  `Meter::Tithe`. So Overclock, Phase Shift, Rice Tax (300 Grub for Honor alone), Forced March, Banner of the Ancestors and Ancestral
  Return are never cast and the meter sits full. roadmap-gaps.md already notes the gap at lines 157 and 165; this adds the place.
  Also never issued by the AI: `SetGate`, `FocusTower`, `Execute`, `Untrain`, `PlanWall`, `PlanLine`, `WorkPlan`, attack-moves and
  queued orders.
- Change: in `meters.rs`, one small rule for each power: Rice Tax whenever ready and Grub is short; Forced March on a brigade far from its
  goal; Banner when a fight of 3 or more regiments wavers; Ancestral Return at a Shrine under attack; Overclock on the busiest production
  building or the best shooters in a fight; Phase Shift to save a losing regiment.
- Verify: a count of powers cast per match in the arena report; the balance tournament.

### SIM-CONQUEST-9 · Spread the once-a-second work over the second
- Kind: performance
- Payoff: medium. Flattens p99. The average does not change.
- Effort: M, Risk: medium. Sim change.
- Confidence: CONFIRMED that they share a tick; LIKELY on the size, which SIM-CONQUEST-7's phase timer would show.
- Evidence: all of these test `tick % 20 == 0`: soak, rivers and seasons (lib.rs:2443), fords and wading (:2518), mending in towns,
  reinforcement, crumbling and drowning (:2568), gut fog (:2662), honor shrines (honor.rs:82), graves (tithe.rs:203), sites (sites.rs:223),
  companies (companies.rs:622), titan (titan.rs:282), shrines (shrines.rs:153), prisoners (prisoners.rs:262, 389), siege (siege.rs:704), the
  verdict (verdict.rs:386). Camps and hamlets look every 10 ticks and so join them. Every second time `survey_towns` (lib.rs:2563)
  floods a square of up to 81 by 81 tiles for each of 8 parties in the same tick. Combat already spreads its work, with
  `(tick + i) % STRIKE_INTERVAL`.
- Change: give each a fixed phase, for example `(tick + PHASE_SITES) % 20`, listed in one table with a test that no phase holds more than
  its share. Survey one party's town every 5 ticks, not all 8 every 40. Skip parties with no wall or gate.
- Verify: per-phase timing before and after; `tests/towns.rs`; goldens re-blessed.

### SIM-CONQUEST-10 · Keep live lists of buildings in place of passes over 2,048 slots
- Kind: performance, cleanup
- Payoff: small to medium. Each pass is only microseconds, so this is about headroom and the nested cases.
- Effort: M, Risk: low if lists keep slot order (then no sim change).
- Confidence: CONFIRMED for the counts, LIKELY for the gain.
- Evidence. Every tick, over all 2,048 slots whatever is built:

  | Pass | Where | Could be |
  |---|---|---|
  | upgrades, growing | `Structures::update` | list of buildings with work left |
  | `link_veins` | veins.rs:84, then linked × candidates of all owners | redone when a vein building is raised, lost or upgraded |
  | `regrow` | veins.rs:201, `rooted` for each hurt living tile | hurt list, every 20 ticks by slot |
  | `wither` | walls.rs:237 | rechecked when veins change |
  | `link_power` | power.rs:43 | redone on the same events |
  | `work_gates` | gates.rs:108 | list of doors |
  | `grow_larvae`, `wear_haste`, towers, production | their files | lists by kind |

  The nested ones cost more. Each Auto gate looks through all 1,536 regiment slots (gates.rs, `called`). Each Choir wall tile asks
  `powered`, which walks every field of every player (power.rs:88-104). 200 wall tiles and 40 fields is 8,000 box tests a tick.
- Change: one `live: Vec<u32>` in slot order kept by `spawn` and `despawn`, and lists by kind built from it. Cache `powered` and
  `rooted` as a bit per slot, recomputed when a stamp changes. `power_stamp` (power.rs:68-74) is the pattern to copy. For gates, ask combat's
  grid for regiments near the gate.
- Verify: goldens unchanged with no bless; a debug assertion that the lists match a full pass; the new bench.

### SIM-CONQUEST-11 · One shared base for camps, garrisons, companies, sites, Shrines and holdings
- Kind: cleanup
- Payoff: medium. New living-world places become about a file each, and bugs like SIM-CONQUEST-12 cannot recur.
- Effort: M to L, Risk: medium. Can be done with no sim change if ties and order are kept.
- Confidence: CONFIRMED
- Evidence:
  - "Which sides have a regiment near this point" is written by hand, each time over all regiment slots, in hamlets.rs:390 and :452,
    sites.rs:230 and :286, shrines.rs:45, companies.rs:380 and :855 and titan.rs:328. Only camps, towers and traps ask combat's grid.
  - The leash, aggro, heal and walk-home rules exist for camps (`camps.rs` `look`) and again for hamlet garrisons.
  - Contracts with a fee, upkeep, a missed payment and a leaving are in both `hamlets/hirelings.rs` and `companies.rs`.
  - `vision.start(&self.regiments, &self.units, &self.terrain, i)` follows every spawn and hand-over by hand, at 18 call sites.
- Change: `world_party.rs` with `Presence` (one pass a second that bins regiments by tile block and answers "who is within N of here"),
  `Post` (home, leash, aggro, heal), `Contract` (fee, upkeep, overdue), `World::hand_over(slot, to, band)` and `World::muster(...)`, which
  spawn or hand over and start sight in one call. Move companies and camps first.
- Verify: goldens `conquest-hamlets`, `-companies`, `-frontier`, `-titan`, `-mercenaries` and `-siege` unchanged.

### SIM-CONQUEST-12 · A Foreclosed creep keeps its master's queued orders after it goes home
- Kind: bug
- Payoff: small. Rare, but creeps can walk off their post toward where a player once sent them.
- Effort: S, Risk: low. Sim change.
- Confidence: CONFIRMED that the plan survives; LIKELY for how far they stray, since the leash may turn them round.
- Evidence: `change_hands` (gc_sim/src/camps.rs:250-255) calls `halt`, which does not clear the plan (regiments.rs:1543).
  `Move::Return` (camps.rs:534) marches it home, and neither `march` nor `Regiments::order` clears a plan. Once it is free,
  `advance_orders` (lib.rs:4018) pops the queue or resumes the attack-move. `company_hands` (companies.rs:554) calls `fresh`, drops
  the brigade and the general, and so is right. The test `a_foreclosed_camp_serves_then_walks_home_whole` uses one plain move.
- Change: use one `hand_over` for both (see SIM-CONQUEST-11), or add `regs.fresh` to `change_hands` now.
- Verify: extend that test with a Shift-queued move and an attack-move, run 30 s past the return, and check every creep is at its post.

### SIM-CONQUEST-13 · What adding things costs today
- Kind: cleanup
- Payoff: medium for developers. The effect table in SIM-CONQUEST-1 removes most of it for units, upgrades and powers.
- Effort: with SIM-CONQUEST-1. Risk: low.
- Confidence: CONFIRMED (counted by searching for a recent example of each)

  | To add | Places today | With an effect table |
  |---|---|---|
  | A building with existing traits | roster, guide prose, model, docs/21, rebake (5) | the same |
  | A building with a new trait | the above, gc_data record and validation, gc_bake, `BuildingStats`, its rule, `stats_of` (10 or so) | 5, if the trait is an effect |
  | A new `Role` | 12 to 18 files (`Role::Dam` and `Role::Barricade` are each in 18) | the same |
  | A wall twist, tower quirk or trap | 5 to 9 files | 5 |
  | A unit with existing traits | roster, guide, model, docs/17, rebake (5) | the same |
  | A unit ability | not possible without a new field on `UnitStats` or `ConquestUnit`, in 6 files or more | roster only |
  | A meter power | about 9 files: `powers.rs` (5 places), gc_data, gc_bake, two in gc_game, replay codec, the AI | roster and AI |
  | A hero ability | `abilities.rs` (kit, rank, cast, text), roster, guide, AI | the same, on purpose |
  | A command | 7 to 11 files, two version numbers and a golden | the same |
  | A faction | 66 files name a faction by variant, tests included; roster, guide, models, voices, AI openings, lobby | not much fewer, but most are art, UI and tests |

- Also: all 16 bits of `BuildingStats::flags` are named. `ANTI_AIR` is the only one nothing reads, and SIM-CONQUEST-3 will want it. The next
  building trait should be a field or an effect.
- Change: do SIM-CONQUEST-1 first. Then add `Faction::ALL` driven tables where gc_game matches on faction for data (`buildings.rs` and
  `conquest.rs` name `Faction::` 68 times between them, tests included).
- Verify: add a throwaway unit with two abilities by editing only the roster.

### SIM-CONQUEST-14 · Allocations inside ticks
- Kind: performance
- Payoff: small. Keeps the "0 allocations a tick" budget honest.
- Effort: S, Risk: low. No sim change.
- Confidence: CONFIRMED
- Evidence: `spread_blow` (gc_sim/src/structures.rs:2293) collects a `Vec` of touching wall tiles, from a pass over every standing building,
  on each engine blow in a Siege. `fling_corpses` (siege_kit.rs:182) grows a new `Vec` on ticks a Flinger's shot lands, and loops
  all slots for each struck wall. `tend_planting` (fieldworks.rs:284) grows one when stakes go up. `wither` (walls.rs:238) and `fall` paths do when
  tiles fall. `settle_ramps` and `weigh_dams` collect only when something changed.
- Change: `spread_blow` needs the two nearest only, so keep a `[(i64, usize); 2]` by insertion. Give `fling_corpses` a scratch list on
  `Manning`. Leave the others, which happen at events.
- Verify: the no-allocation test from SIM-CONQUEST-7, with a Siege world.

### SIM-CONQUEST-15 · Docs that no longer match the code
- Kind: docs
- Payoff: small. New work starts from these files.
- Effort: S, Risk: low.
- Confidence: CONFIRMED
- Evidence:
  - docs/10-architecture.md:245 describes abilities composed in data. None are.
  - docs/04-economy.md still says trading with and raiding the Grubfolk is not built. It is (`hamlets.rs`).
  - docs/05-combat.md:335 says metamorphosis is not built (it is, `evolve.rs`), and :280 says air units fly.
  - docs/03-factions.md:18 says Titan Events are not built. They are (`titan.rs`).
  - The roadmap gap list says Foreclose is not built. It is (`PowerEffect::Foreclose`). The file has no rows for unit
    abilities, the air layer or research.
  - The Caravan's roster text says a delivery pays 40 Grub plus 1.2 a tile; its data is 37 plus 1.1 (`data/rosters/carrion_concord.ron`,
    `trade`). The Guide shows the text.
  - The header of `gc_sim/src/powers.rs` says heroes are not in Conquest yet.
- Change: correct each, and add the three missing rows.
- Verify: read-through. A gc_bake test could compare the Caravan's text with its numbers.

---

## Questions asked

**What runs every tick that need not?** The table in SIM-CONQUEST-10 (buildings) and the list in SIM-CONQUEST-9 (whole-second work). Over
tiles, only `survey_towns` is large, every 40 ticks. Rivers, fires, stakes and ramps already skip when nothing changes.

**Hidden allocations?** SIM-CONQUEST-14. None found in the steady economy, production, power, veins or living-world ticks.

**A shared "world party"?** SIM-CONQUEST-11.

**Rules seldom seen in play.** I can count orders in code, not in matches people played. Never used by computer players: six of the ten
powers (SIM-CONQUEST-8), gate modes, tower focus, planned walls, executing prisoners. Built rules that depend on a rare moment: Foreclose
(needs a sleeping camp within 12 tiles of the point), the hermit (once a Tremor, only with Titan Events on), loopholes (needs a level 3 Clans wall
under every soldier). A per-match counter by command kind in the arena report would answer this properly.

**Where Conquest is thin beside Warcraft III**, judged from the data:

| Area | Warcraft III | Here | Gap |
|---|---|---|---|
| Unit identity | nearly every unit has a spell or passive | text only for most | SIM-CONQUEST-1 |
| Tech | tiers plus 10 to 15 upgrades a race | 3 tiers, wall, tower and bridge levels, Brood evolutions | SIM-CONQUEST-2 |
| Counters | attack type against armour type | charge, reach, mass, facing; a printed class table not applied | SIM-CONQUEST-4 |
| Air | a full second army | none | SIM-CONQUEST-3 |
| Items | about 100, many with uses | 12, all passive, 3 slots | room for one-use items from hamlets: a small table and one command |
| Map control | mines, camps, shops | camps, hamlets, sites, Shrines, companies, dams, bridges | ahead of it |
| Mid-game goals | camps, expansions | Tremors, Blooms, Heartbeat, Shrines, the Heart, the Old Mouth | ahead of it |
| Comebacks | upkeep taxes the bigger army | the same upkeep (100, 75 and 55% of Grub, economy.rs:146); ransom and recruit pull the other way, to the winner | small |

The living world and the ground are the strong half. The army and tech half is where the next big gain is.

---

## Checked and fine

- **Sandbox commands in network games.** `apply` runs `SpawnRegiment`, `TuneUnit` and `RemoveStructure` from any player, but the host drops them:
  `is_player_order` (gc_sim/src/lib.rs, just above `PlayerCommand`) is checked at gc_net/src/lan.rs:1188.
- Hero Blink and a wall: heroes cannot man walls (`mans_walls` goes by class), so SIM-CONQUEST-6 is only Phase Shift.
- Towers' target search uses combat's grid, not a pass over regiments.
- Chords are found again only when buildings change; `power_stamp` moves only on a real change.
- Scratch lists in economy, reinforcement, camps, hamlets and clearing are reused. Graves are capped at 48.
- A dead worker's load and a building paid for but not laid are both given back once, not twice (`stop_work`, `clearing.stop`).
- The contracts loop that removes while it walks steps its index back. No hireling is skipped.
- A plan's place in the pool is keyed by the owner kept with it, so a regiment changing hands does not corrupt the pool.
- A returned creep's brigade and building job are dropped; only its plan stays (SIM-CONQUEST-12).
- Siege jobs check the building's generation, so a reused slot is never attacked by mistake.
- A dam's burst empties its store, so water is not counted twice. `threatened` changes only when its list does.
- Rivers and fords are weighed once a second, or while a front moves.
- `tend_camps` also mends heroes and picks items up, and returns early on a map with no camps. Harmless today: every Conquest map has
  camps, and Sieges have no items to find. Worth moving when SIM-CONQUEST-11 is done.
- Two command codecs (wire and replay) are separate on purpose; merging them was dropped in October.
- Silence the Chord, Hostile Takeover, Tuners' repair and trading between allies are known gaps in `docs/quick-reference.md`.
