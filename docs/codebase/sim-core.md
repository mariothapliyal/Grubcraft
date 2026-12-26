# Map: the simulation core (`gc_sim` battle half, `gc_fixed`)

For a developer new to the area. This covers the world, the tick, regiments, combat, bodies, formations, morale, champions, generals, heroes, abilities, prisoners, vision, events, deployment, the verdict, forking and hashing. Movement (nav, brigades, arrange, steering, routes) and Conquest (buildings, economy, walls, rivers) have their own maps.

Design: docs/05 (combat), docs/10 (architecture), docs/28 (every soldier fights), docs/29 (restart plan and "holding until bloodied"), docs/37 (the commander on the field), docs/43 to 45 (heroes, abilities, prisoners), docs/12 and docs/perf-log.md (budgets and measurements).

## The ideas to hold on to

- **Lockstep.** Every machine runs the same `World` from the same `MatchSetup` and the same `PlayerCommand`s, and must arrive at the same bits. Nothing else is sent. So the simulation has no floats, no clock, no threads, no hash maps and no unordered iteration.
- **Twenty ticks a second.** One `World::tick(&commands)` is 50 ms of game time.
- **A regiment is a block; its men are real.** Blocks move, turn and collide as blocks. Inside a fight each man has his own hit points and a body that can be pushed off his slot. Man `k` of a regiment always stands in slot `k`; when men fall, the back ranks close up.
- **The rules live here and nowhere else.** The game, the AI and the replay viewer read the world through public views and change it only with commands.

## Crates

- **`gc_fixed`** is the number library: `Fx` (Q16.16), `FxVec2`, `Angle` (a `u16`, 65,536 to the turn, wraps by itself), `isqrt_u64`, a baked sine table and `Pcg32`. `Fx` products round down, so `a * b` and `-(a * -b)` can differ by one raw step. Long products are done in `i64`, `u64` or `u128` by hand. Clippy forbids float arithmetic here and in `gc_sim`.
- **`gc_sim`** is `no_std` with `alloc`. It has no unsafe code and no trait objects.
- **`gc_data`** bakes the tables. `gc_sim` does not depend on it: `gc_game/src/conquest.rs` (`unit_of`) and its neighbours turn records into `UnitStats` and `ConquestUnit`. A flag that `unit_of` does not copy does nothing in play.

## Modules

| Module | What it is for |
|---|---|
| `lib.rs` | `MatchSetup`, `World` and setting it up, `SIM_VERSION` |
| `unit.rs`, `command.rs` | `UnitStats`, `Formation`, `Mass`; `Command` |
| `tick.rs`, `apply.rs` | `World::tick`, every system in its order; `World::apply`, an order carried out |
| `hunting.rs`, `spawning.rs`, `casting.rs` | Marching and attack-move (`advance_orders`, `foe_near`); regiments taking the field; faction powers used |
| `waters.rs`, `ground_change.rs` | Fires, floods, fords and frost in the tick; ground cleared or changed |
| `views.rs`, `checks.rs`, `world_hash.rs` | The public views; what a player may do now (`can_*`); the state hash |
| `regiments.rs` | The `Regiments` pool: one array per field, made by the `regiment_fields!` macro. Handles and spawning. `regiments/`: `marching.rs` (`step_movement`, squeezing past friends), `ordering.rs`, `men.rs` (hit points, places), `view.rs` |
| `combat.rs` | `Combat` and its shared numbers. `combat/`: `block.rs`, `grid.rs` (the neighbour grid), `contact.rs` (contacts and charges), `crowd.rs` (`make_way`, `make_room`, `own_place`), `push.rs`, `round.rs` (going round a flank), `melee.rs`, `duel.rs`, `volleys.rs`, `aimed.rs` (heroes' aimed blows) |
| `bodies.rs` | Men pushed off their slots: easing back, routs scattering, enemies colliding |
| `formation.rs` | Pure geometry: slot offsets, ranks, files, wedge shape |
| `morale.rs` | Once a second per regiment: gains, losses, states, breaking, fleeing, rallying. `WHY_*` bits say why, for the screen only |
| `generals.rs` | The field commander: who he rides with, whom he steadies (`led`), his speech, his fall. `each_led` is the aura helper |
| `champions.rs` | Duels before the lines meet in Field Battles |
| `veterancy.rs` | Experience from kills, three ranks |
| `stances.rs` | Who is hostile, allied or handed over. Titan-spawn and grubfolk are parties 6 and 7 |
| `heroes.rs` | `Heroes`: the roster of up to three heroes a player, levels, experience, falling and returning, ability zones |
| `abilities.rs` | `Kit`: two abilities for each of twelve heroes, with helpers (`round`, `on_line`, `blink`, `shake`, `hurt`) |
| `tricks.rs` | What a troop does by itself (`UnitStats::tricks` bits: terror, acid, salvos, healing). Its rules are called from combat, morale, vision and structures; `World::tricks` does the rest, and `World::tricks_late` what puts new regiments down, once the tick's dead are counted |
| `standards.rs` | Fallen standards ([52](../52-standards.md)): planted by `World::plant_fallen` right after the tick's dead are counted, before anything new can take their slots; carried, brought home or rotten in `World::tend_standards`, once a second. The trophies are two bits of the side's `Lore` |
| `items.rs` | Hero items and their bonuses |
| `prisoners.rs` | Surrender, held lots, ransom, recruiting, execution |
| `vision.rs` | Fog, hiding, ambushes. Off on maps with neither cover nor fog |
| `lines.rs` | Whether a hill or a deep wood stands between two places (line of sight), for `vision.rs` |
| `orders.rs` | `Step`, `Queue`, `Plan` and the `Plans` pool behind Shift orders and attack-move |
| `events.rs` | What happened this tick, for sound, alerts, the chronicle and the summary |
| `deploy.rs` | The deployment phase of a Field Battle |
| `verdict.rs` | Who has won; `Judge` |
| `fork.rs` | Scratch worlds for the AI (`scratch`, `spawn_standing`) |
| `state.rs`, `hash.rs` | The `State` trait (hash; write and read for tests) and `StateHasher` (streaming xxh3) |
| `scenario.rs` | The drill and the test maps that the benchmarks and tests share |

## Who owns what

`World` owns everything. The parts that matter most here:

- `regiments: Regiments`: about 108 listed fields per slot, plus the hand-kept arrays `hp`, `men` (32 a slot), `plan` with its pool `plans`, `why`, `step_with`, `files_floor`, `step_arc`, `alive`, `generation` and `free`. Default capacity is 1,536 slots.
- `combat: Combat`: the grid (rebuilt every tick), volleys in flight (a pool of 2,048), contact and crowding scratch.
- `nav`, `brigades`, `steering`: movement, see the movement map.
- `vision`, `generals`, `champions`, `heroes`, `prisoners`, `stances`, `deploy`, `judge`, `events`.
- `conquest: Option<Conquest>`: present in Conquest and Siege only.
- Three random streams used every match: world, combat and events. Weather, Titan Events and Gut Fog draw from streams of their own, so a new draw in one never shifts another. Give a new system its own id in `streams`.

A `RegimentHandle` is an index and a generation. Always go through `Regiments::resolve`; a bare index may be somebody else a tick later.

`World` can be moved to another thread but not shared between threads, because `Combat` keeps two scratch counters in `Cell`s for its grid searches. The AI's rehearsals move a scratch world to each worker for this reason.

## One tick, in order

R is the pool capacity (1,536), not the number alive. "Staggered" means each regiment takes its turn on its own tick, by slot number.

1. Summoned regiments whose time is up go. Over R.
2. Commands, in the order given (`World::apply`). Each move order also finds its own place among friends (`stand_back`, `Combat::own_place`).
3. Conquest: men on walls released.
4. `advance_orders`: finished steps give way to the next in the queue; hunting regiments look for a foe every 5 ticks, in the grid built on the **previous** tick.
5. Events cleared, sky moved on. Once a second: soaking, rivers, seasons.
6. While armies deploy, the tick ends here.
7. `Combat::before_move`: the grid is built, friends make room (every 4th tick, staggered), contacts and charges are found, skirmishers step back (every 5th tick), attackers chase or go round.
8. Steered heroes, lines pushing (`push_lines`), brigades, route searches (a fixed budget of work each tick), then `Regiments::step_movement`.
9. `bodies::step`: men ease, scatter and push apart. Cost follows the men awake, not all men.
10. Fire, floods, fords.
11. `Combat::after_move`: each regiment in melee strikes once a second (staggered), then heroes' aimed blows, then volleys loosed, then volleys landing, then the dead are cleared away.
12. `abilities`: zones pulse, casts resolve. Then the towers and the Conquest half, `tricks` once they too have killed, the dead counted, then `abilities_late` (summons and raised dead, last, so they never take the slot of a regiment whose dead are not counted yet).
13. Powers and orders wear off; `generals`, `heroes`, then `morale::update` (once a second, staggered, half a second away from blows).
14. Prisoners, honor, champions, vision (each regiment looks every 4th tick), events closed, tick count up, the judge, surrender.

What it costs, on the cloud container of 2026-12-21: the recorded 6,000-soldier field battle has a median of 0.44 ms and a 99th percentile of 1.2 ms; a six-player Conquest benchmark 1.3 ms and 3.9 ms; a real 20-minute six-player match against computers 0.3 ms and 1.4 ms. The melee turn is the largest part of a big battle.

## Invariants

- **Order.** Loops run in slot order, and every tie is broken by slot number. A search over the grid can meet the same regiment more than once (it is filed in every cell it touches): fold in a way that repeats do no harm, or use `Combat::each_near`, which drops repeats.
- **Dice.** Each stream is drawn from in one fixed order. Ability damage never touches the combat stream. A draw that happens only on some machines is a desync.
- **No allocation in a tick.** Pools are sized at set-up. The accepted exceptions are ground and grid changes, such as a building going up. `tests/no_alloc_in_tick.rs` checks the drill (champions and generals on, no heroes, no Conquest), and `gc_bench` counts allocations in its scenarios.
- **Everything that decides play is hashed.** `World::hash_system` hashes 15 named systems in order. When a system is optional, hash it only when it is in use, so old golden replays keep their hashes.
- **The heap budget is 8 MB** in the grand battle, and it stands at 7.2 MB. A byte per man costs 49 KB; a byte per slot 1.5 KB. This is why `Plan` lives in a pool.
- **The world is never mutated outside set-up and `tick`.** The game relies on it, and the replay format depends on it.

## Versions to bump

- `SIM_VERSION` (`gc_sim/src/lib.rs`): any change to how a match plays out.
- `FORMAT` (`gc_replay/src/lib.rs`): what a replay file stores, including a new field of `UnitStats`, `ConquestUnit` or `MatchSetup`, or a new command.
- `PROTOCOL` (`gc_net/src/proto.rs`): what goes over the wire.
- Use `scripts/rules-bump.py`; the pre-PR script checks the numbers.
- After a play change, re-bless and pin the golden replays in the same PR, as `replays/README.md` says. The `PINNED` table in `gc_replay/tests/goldens.rs` ties the hashes to the version.
- A new command needs a wire tag, a replay tag and a golden replay that uses it; a test counts the kinds covered.

## Where to make common changes

- **A new field for every regiment:** add one line to the `regiment_fields!` invocation in `regiments.rs`. That gives it allocation, reset and hashing. Do not add a bare `Vec` to the struct unless it is not one value per slot.
- **How hard a melee blow lands:** the chain of multipliers in `Combat::after_move`. A hero's aimed blow repeats the same chain in `aimed_blow`, so change both.
- **How hard a volley lands:** `falls_on` in `combat/melee.rs`, for regiments and towers alike.
- **A morale source:** `morale::update`, with a `WHY_*` bit so the screen can say why.
- **An aura round a unit:** follow `generals::each_led`, which runs on the once-a-second turn.
- **A hero ability:** a row in `Kit` and an arm in the cast code of `abilities.rs`; the text lives in `data/rosters/*.ron`, and a test checks that both agree.
- **A unit ability:** a roster entry is text only until it has a rule. One that works by itself is a bit in `gc_data::tricks::BY_NAME` and the same bit in `gc_sim::tricks` (the game checks at compile time that they agree), the rule itself, and `built: Some(Rule)` in the roster, which is what bakes the bit in.
- **A new public view:** return plain values or handles, never a mutable borrow. Put anything the AI may read through `sees` first, or it cheats.
- **A new optional system on `World`:** add it to `World::new`, `hash_system`, and, if a rehearsal needs it, `scratch` or `spawn_standing` in `fork.rs`.

## Gotchas that cost past authors time

- **State that hides between ticks.** Four things carry over and are easy to miss in any copy: the combat grid of the last tick (attack-move reads it), the order of the free list in the volley pool (it decides which slot, and so which die, comes next), the regiments' own free list, and `step_with`, `files_floor` and `step_arc`, which are not in the field macro.
- **`led` is last tick's.** Generals update after combat, so combat reads the flag set on the tick before. That is on purpose.
- **Undead have morale 0.** Zero means "never routs", so any percentage of morale must skip them.
- **`why` is screen-only.** It is not hashed. Never let a rule read it.
- **Siege rules are a Siege's alone.** `Combat::engines` is filled only by the Siege set-up. In Conquest a Battering Ram fights like any one-man regiment and has no roof. The owner approved this (docs/48, "Calls"), though the Guide's text does not say so.
- **Attack-move needs a plan.** Each player has `PLANS_EACH` (96) plans, more than a full army; beyond that an attack-move marches plainly.
- **Heroes on foot are regiments of one man** with their own rules in several places: `hero_level` in the melee chain, `HERO_EXPOSED_PERCENT`, steering, and breaking out.
- **Changing the order of draws re-blesses everything.** If you only make code faster, check that the golden hashes do not move at all.
- **Vision is off on open maps.** A test without cover and without fog sees everything, so an ambush rule needs a map with cover to be tested.
- **The roster promises more than the rules do.** Some unit abilities, all class counters and flying exist only as data and Guide text. Search `gc_sim` before relying on one.
- **Doc comments drift onto the wrong item** when a function is inserted between a comment and its function. A few are wrong today.

## Snapshots, replays and forks today

- There is no way to write a `World` to bytes (issue #59 is parked). `World` can be cloned: the replay's past and the war scroll keep copies.
- A replay is the set-up and the commands. `gc_replay::Replay::verify_on` plays it on from any world, checking the hashes, and `gc_match::rebuild` plays it to a tick on a thread. A player who rejoins a network match does the same with the host's turns.
- The replay viewer jumps forward by simulating, and cannot go back.
- The AI's rehearsals use `World::scratch` (the map without anybody) and `spawn_standing` (a regiment as it stands). They do not need to be exact.

## Tests that guard what

In `crates/gc_sim/tests` unless said otherwise (`tests/common/` holds the helpers they share: giving an order, putting a regiment or a building on the field, running the clock):

- **The rules of the house:** `determinism` (a golden hash), `no_floats`, `no_alloc_in_tick`, `fork`.
- **Fighting:** `combat`, `weapons`, `plough`, `lines_push`, `brace_and_fall_back`, `holding`, `morale`, `veterancy`, `champions`, `generals`, `ambush`.
- **Orders:** `commands`, `new_orders`, `order_queue`, `order_response`, `formations`, `crowding`, `make_way`, `deploy`, `teams`, `parties`.
- **Endings and reports:** `verdict`, `victory`, `events`, `feedback`.
- **Sight and ground:** `fog`, `torches`, `sky`, `terrain`.
- **In `src`:** `ability_tests`, `hero_tests`, `field_hero_tests`, `prisoner_tests`, `steer_tests`; `every_field_reaches_the_state_hash` in `regiments.rs`.
- **Whole matches:** `gc_replay/tests/goldens.rs` plays the 32 golden replays and compares the pinned hashes. This is the net that catches an accidental rules change.
- **Speed:** `tools/gc_bench` gates tick time, heap, allocations and instruction counts against `baseline.json`. The instruction count is the number to trust on shared machines.

To chase a desync or a moved golden, compare `World::system_hashes` tick by tick. It names the first system that differs. The name `regiments` covers twelve subsystems at the moment, so look inside it by hand.
