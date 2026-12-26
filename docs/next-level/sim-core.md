# Findings: sim-core

Area: `gc_sim`'s battle half and `gc_fixed`, at main 4827c14 (SIM_VERSION 126, replay FORMAT 75, network PROTOCOL 64). Read-only: nothing was built or run. Timings are from `gc_bench` and `match_speed` runs in a 4-core cloud container on this commit (the numbers are in [50](../50-next-level.md#where-the-game-stands)).

Paths are under `crates/` unless they start with `data/`, `docs/`, `assets-src/` or `tools/`.

## Top 5

1. **SIM-CORE-1.** The rosters and the in-game Guide promise 39 unit abilities, class counters and four flying regiments that the simulation does not have. First tell the truth in the Guide, then build them on hooks that exist.
2. **SIM-CORE-2.** Run the simulation and the AI on a worker with two identical worlds that swap. No render snapshot, no change to the views, no rules change. Takes up to 0.9 s AI ticks and 1 to 14 ms sim ticks out of the frame.
3. **SIM-CORE-3.** Save and continue from the recording the game already keeps. Every hard part exists.
4. **SIM-CORE-4.** Attack-move silently becomes a plain march for a player's 33rd regiment and beyond, while a legal army is 40 regiments. Small fix.
5. **SIM-CORE-5.** `World: Clone` gives exact in-memory snapshots for one derive per type. It makes replay rewind possible and removes the hand-kept copy lists.

---

### SIM-CORE-1 · The game promises abilities, counters and flyers that the rules do not have
- **Kind:** mechanic (and a truth bug in the Guide)
- **Payoff:** huge. Factions would play as differently as they read, and a player who follows the Guide's advice would get what it says.
- **Effort:** stage 1 M; stage 2 L (in slices of S to M each); stage 3 L. **Risk:** stage 1 low; stages 2 and 3 high for balance. Stage 1 changes no rules. Stages 2 and 3 do (SIM_VERSION, FORMAT for new `UnitStats` fields, re-bless, balance runs).
- **Confidence:** CONFIRMED
- **Evidence:**
  - Unit abilities are text only. `unit_of` (gc_game/src/conquest.rs:186-245) copies stats, worker traits, `undead`, `hatches`, `consumed`, `burrows` and `builds_only`; `UnitStats` (gc_sim/src/lib.rs:460-505) has no place for a class, a flag or an ability. A search of `gc_sim`, `gc_data` and `gc_match` for each name finds no rule for these 39:
    - Ember (data/rosters/ember_clans.ron:572-930): Fire Arrows, Kiai, Ride Down, Parthian Shot, Rocket Salvo, Screaming Fire, Fire Pots, High Watch, Bound Chains, Spirit Flame.
    - Brood (brood.ron:458-804): Swarm Instinct, Hunker, Digest, Mending Ooze, Acid, Tunnel, Ambush, Scything Arms, Root, Spines, Spore Bomb, Antennae, Larva Sac, Devour.
    - Choir (choir.ron:471-686): Shatter, Refraction, Sonic Pulse, Phase Charge, Glint, Mobile Resonator, Tuning Fork, Sonic Beam.
    - Concord (carrion_concord.ron:599-791): Audit, Unfeeling, Repossess, Dread Light, Interment, Stitched Together.
    - All four: Terror (ember_clans.ron:855, brood.ron:811, choir.ron:692, carrion_concord.ron:797).
  - Built and not in that list: Brace, Pike Wall, Formation Discipline, Wedge, Undead, Metamorphosis, the summons' time limits, the siege kit (in a Siege), workers and caravans, and all 24 hero abilities.
  - The Guide lists every one as fact: gc_game/src/guide_data.rs:1308 turns each ability into a card with no "not built" mark. Tips build on them: data/guide/carrion_concord.ron:105 (Dread Light drains morale), data/guide/ember_clans.ron:124 (War Kites see 18 tiles and only archers and flyers can answer them).
  - Class counters: data/guide/classes.ron:22 on gives multipliers (Spear against Cavalry 1.5), shown as "Strong against Cavalry (x1.5)" (guide_data.rs:1232-1252, asserted at 1913). Neither damage chain has a class term: melee gc_sim/src/combat.rs:3123-3190, volleys `falls_on` combat.rs:3942-4008. The data file says the battle code "does not apply all of it yet"; it applies none. docs/05:311-323 describes them as the counter system.
  - The baked flags `UNIT_TERROR`, `UNIT_ANTI_AIR`, `UNIT_SIEGE_ONLY`, `UNIT_FRIENDLY_FIRE`, `UNIT_DIRECT_FIRE`, `UNIT_DETECTOR` and `UNIT_CRYSTAL` (gc_data/src/conquest.rs:341-350) are read nowhere outside gc_data. `UNIT_FLYING` is read only by the footprint and clearance checks.
  - Flyers walk. War Kite, Drone-Moths, Skyglass and Lantern Wraiths carry `Flying` (ember_clans.ron:809, brood.ron:724, choir.ron:608, carrion_concord.ron:703). `gc_sim` has no flying, and assets-src/models.ron:225-226 says "the game has no flying layer yet". Walls, cliffs, water and swords all stop them, while the Guide says "Flies".
  - Artillery fires ordinary arrows: every regiment's shot is `TowerShot::Arrows` at one target regiment (combat.rs:3297), so no burst, no minimum range and no friendly fire, against docs/05:274-276.
  - It is known in one place only, docs/quick-reference.md:278, which names three. It is missing from `roadmap-gaps.md`.
- **Change:**
  1. *Truth (M).* Give each unit ability and flag a `built` mark in the roster, as faction powers have (`built: Some(..)`). The Guide shows unbuilt ones under "Planned" or hides them, and stops printing counter multipliers. Fix the tips. Add a test on the pattern of `every_heros_abilities_are_the_simulations`, so a `built` ability with no rule fails.
  2. *Build by hook (L, one PR a hook).*
     - Counters and percent bonuses: a `class` and a small percent table in `UnitStats`, one factor in each damage chain. That one hook gives the counters, Audit, Scything Arms, Ride Down, Unfeeling and Sonic Beam.
     - Auras on the once-a-second morale turn, following `generals::each_led`: Terror, Dread Light, Mending Ooze, Tuning Fork, Screaming Fire, Swarm Instinct.
     - Bursts: let a regiment loose `TowerShot::Blast` (the splash code at combat.rs:3400-3431 exists), with a minimum range and friendly fire: Rocket Salvo, Larva Sac.
     - Timed marks on the target: Acid, Spore Bomb.
     - Stances as kinds of Brace: Hunker, Root.
     - Buttons on the hero ability helpers (`round`, `blink`, `shake` in abilities.rs): Kiai, Sonic Pulse, Phase Charge, Devour, Interment.
  3. *A flying layer (L).* Straight-line movement, no terrain cost, hit only by shooters and other flyers. Until then the four units need honest text.
- **Needs the owner:** this makes described rules true, but it moves balance, and stat changes are barred. Suggest stage 1 now, then counters and Terror first as they show most.
- **Verify:** the new roster test; a unit test per hook; the balance tournament before and after; Guide screenshots.

### SIM-CORE-2 · Move the simulation and the AI off the frame with a twin world
- **Kind:** performance
- **Payoff:** huge. Frames stop waiting for the simulation. The worst hitches in a long Conquest match go away from the picture.
- **Effort:** L. **Risk:** medium. No rules change, no version bump.
- **Confidence:** CONFIRMED for the facts below; LIKELY for the size of the gain on the owner's machines (a trace on the M1 Air would settle it).
- **Evidence:**
  - Everything runs inside the frame: `App::step` calls `recorder.tick` or `world.tick` (gc_game/src/main.rs:7230-7241), the offline loop at 5600-5655, the network loop at 7440-7480 with `minds.tick` beside it.
  - Fresh timings, 20-minute matches against computers: six players, sim p99 1.38 to 1.44 ms and worst 9.5 to 14.5 ms; AI p99 0.85 to 0.97 ms and **worst 800 to 898 ms**; 12 to 14 ticks over 16.7 ms in a match, all from the minds. Four players: AI worst 781 ms. (`match_speed*.log`)
  - A frame may also catch up by as many as 8 ticks (`MAX_TICKS_PER_FRAME`, main.rs:710), so one long tick makes the next frames long too.
  - A copied render snapshot is the wrong cut. The game calls about 150 different `World` methods from 94 files, and main.rs alone uses `self.world` 271 times. Drawing 600 regiments needs about 200 to 300 KB a tick, but the HUD also asks for buildings, economy, siege, hamlets, plans, `can_build` and the wall planners, which would all have to be copied or rewritten.
  - Ownership can move: `World` is `Send` (the AI already moves scratch worlds into threads, gc_ai/src/rehearsal.rs:141-159), and the game changes `self.world` only at set-up and through the tick.
- **Change:** keep two worlds that have run the same turns. The frame reads the front one. When a tick is due, a worker runs it on the back one with that tick's commands; at the next frame the main thread swaps them and hands the old front back, to be brought level with the same commands. All `&World` code stays as it is.
  - The worker does two ticks per 50 ms, 1 to 5 ms in all. Memory grows by one more simulation (7 MB in the grand battle, 22 to 27 MB in long Conquest matches), which is small against 6 GB.
  - Start the worker's tick when it is due, not early, so an order is applied on the same tick as today and shown at most a frame later. Regiments are drawn between two positions already, which hides it.
  - Sounds, the chronicle, marks and alerts read `world.events()` once per tick (main.rs:7245-7290), so a swap must wait until the frame has read the front world's events.
  - Record on the worker's first pass only.
  - In test builds, compare both hashes every few ticks. A free desync check.
  - The minds think on the worker, on the resting world. An 0.8 s planning tick would then freeze the units rather than the picture, so the AI's planning still has to be cut into slices (see the AI findings).
  - Order of work: (a) SIM-CORE-5, so the twin can start from any world; (b) put `world`, `recording` and `minds` behind one `Match` object with `submit`, `poll` and `front`; (c) move the tick; (d) move the minds.
- **Verify:** the golden replays through the twin path; a hash check between twins across a whole match; a frame-time trace of a six-player match before and after.

### SIM-CORE-3 · Save and continue from the recording the game already keeps
- **Kind:** quality
- **Payoff:** huge for one-hour matches. Leave a match and come back to it, and a crash costs a minute at most.
- **Effort:** M (a few days with the lobby and menu). **Risk:** low. No rules change; a save, like a replay, belongs to one SIM_VERSION.
- **Confidence:** CONFIRMED
- **Evidence:**
  - Every match is recorded and written out once a game minute (`SAVE_EVERY`, gc_game/src/replays.rs:24, used at main.rs:5678).
  - `gc_match::restage::world_at(replay, tick)` (gc_match/src/restage.rs:25) already rebuilds the world at any tick.
  - Minds can already join in the middle of a match: `cover_mind` (gc_game/src/conquest_ai.rs:143) and `field_mind` (gc_match/src/cover.rs:100), used for players who drop out.
  - Missing: a recorder that carries on (`Recorder::new` asserts tick 0, gc_replay/src/lib.rs:1926 and 1983) and the lobby's set-up stored beside the recording.
  - A snapshot of the state would be far more work: only `Regiments` has a writer, and no other system can be written out or read back (see question (b)).
- **Change:** store the lobby's `MatchStart` with the recording; add `Recorder::resume(replay)`; add "Continue" to the main menu with a progress bar while the match plays forward; seat fresh minds. For a network match, the host resumes and the others use the rejoin path that exists.
- **Limits to say plainly:** loading replays the match, so it takes ticks times tick cost: a 30-minute match is 36,000 ticks, about 11 to 20 s at the medians measured here. Computer players come back with fresh minds, as they do after a drop-out. A game update makes a save unplayable.
- **Verify:** a test that saves at tick N, resumes, plays on with the same commands and gets the same final hash as a match without the break; one for each of Field Battle, Conquest and Siege.

### SIM-CORE-4 · Attack-move becomes a plain march past the 32nd regiment, and nobody is told
- **Kind:** bug
- **Payoff:** big. "Everyone, attack-move there" is the commonest order in a big battle, and today part of a full army walks into the enemy without turning to fight.
- **Effort:** S. **Risk:** low. Changes the rules (SIM_VERSION, re-bless only the replays where a side goes over 32).
- **Confidence:** CONFIRMED
- **Evidence:** `PLANS_EACH` is 32 (gc_sim/src/orders.rs:41). `apply` for `AttackMove` starts the march, then calls `regiments.fresh(..)` (lib.rs:2863-2906), which ignores the `false` from `set_plan` (regiments.rs:1219-1246), so the regiment keeps marching with no hunt. An entry is held until the regiment arrives. Armies are larger: `MAX_ARMY` is 40 (gc_ui/src/lobby.rs:709), and Conquest's 150 supply at 3 to 4 a regiment is 37 to 50. `issue_march` (gc_game/src/main.rs:3939) says nothing; only the drawn road counts the room (4070-4090). docs/10:209 records the cap as a memory saving, not as a rule wanted for play.
- **Change:** raise `PLANS_EACH` to 64. A plan is about 125 bytes, so eight parties need about 32 KB more, against 0.78 MB of heap room left in the grand battle. Update the text at main.rs:4084 and docs/10:209, and show a line when an order is still refused.
- **Verify:** a test that sends 40 regiments on an attack-move and finds 40 hunting; heap in `gc_bench`; golden replays. Do it with SIM-CORE-8, since more hunters mean more searches.

### SIM-CORE-5 · Derive `Clone` for `World` and stop copying it by hand
- **Kind:** quality
- **Payoff:** big. Replays can go backwards, the twin world can start from anything, and tests can branch a battle.
- **Effort:** M. **Risk:** low. No rules change.
- **Confidence:** CONFIRMED
- **Evidence:**
  - `World` (gc_sim/src/lib.rs:1360) is made of vectors, plain values and `Arc`s. There is no unsafe code and no trait object, so nothing stops a derive. About 25 of its parts already have it (terrain, sky, fires, flood, rivers, heroes, steering, camps, siege and others). `Regiments`, `Plans`, `Combat`, `Nav`, `Vision`, `Champions`, `Events`, `Conquest`, `Brigades`, `Structures` and `Economy` do not.
  - The hand lists have already hidden things: `Regiments::copy_from` (regiments.rs:976-992) restores `step_with`, `files_floor` and `step_arc` by name, because the field macro's `write_slot` and `read_slot` leave them out.
  - The replay viewer can only jump forward, by simulating inside one frame (gc_game/src/main.rs:5594-5610).
- **Change:** `#[derive(Clone)]` through the macro and the types above. In the replay viewer keep a clone every two game minutes, thinned to about 15, and rewind from the nearest. A Conquest world is about 20 MB, so 15 cost about 300 MB; keep fewer on small machines.
- **Verify:** a test that clones a world in the middle of a battle and in the middle of a Conquest match, runs both for 2,000 ticks and compares the hashes each tick.

### SIM-CORE-6 · Routed regiments run away from what they see, not home
- **Kind:** mechanic
- **Payoff:** big. A rout becomes something to exploit or to save: a line streams back to its hall or general and can be rallied there, as in Shogun.
- **Effort:** M. **Risk:** medium. Changes the rules (SIM_VERSION, re-bless, balance run).
- **Confidence:** CONFIRMED
- **Evidence:** `morale::flee` (gc_sim/src/morale.rs:598-662) adds up "away" from every seen foe within 20 tiles, weighted by nearness, aims 10 tiles that way and clamps to the map edge. Nothing in it knows where home is, though docs/05:245 says "Flees toward its home". So routers run deeper into enemy country or pile up on the map's edge. No order or place helps them rally; ten clear seconds does it anywhere.
- **Change:** blend the direction with the way home, unless that way points at the foes. Home is `World::reinforce_spot` (lib.rs:1672) in Conquest, and the general or the side's deploying ground in a Field Battle. Let a regiment rally in 5 s instead of 10 within the general's reach or near a hall. Keep today's rule when there is no home.
- **Verify:** tests for both modes (a broken regiment with foes to the east and its hall to the west ends nearer the hall; one with foes between it and home does not run into them); the Field Battle balance table.

### SIM-CORE-7 · Hero abilities allocate during the tick, and the test cannot see it
- **Kind:** test/CI
- **Payoff:** small in time, medium in trust: the zero-allocation rule is a stated budget, and heroes, the largest new system, are outside its test.
- **Effort:** S. **Risk:** low. No rules change.
- **Confidence:** CONFIRMED
- **Evidence:** in gc_sim/src/abilities.rs, `round` (1064) and `on_line` (1082) collect into a new `Vec` on every cast and every zone pulse; also `culled` (943), `built` (1152) and `grow_graves` (1324). `Combat::whiffs` (combat.rs:882, pushed at 3545) and `Events::staged` (events.rs:408) grow once when first used. tests/no_alloc_in_tick.rs runs only the drill, without heroes or Conquest, and no `gc_bench` scenario has a hero.
- **Change:** one scratch vector on `Heroes`, sized to the pool at set-up; capacity for the other two. Then run the test on a hero fight and a short Conquest as well, with the accepted exceptions (ground and grid changes) named in the test.
- **Verify:** the wider test, green. The golden hashes must not move.

### SIM-CORE-8 · A hunting regiment counts friends over the whole pool for each foe it looks at
- **Kind:** performance
- **Payoff:** medium. Up to about 1 ms off the worst ticks when large armies meet on attack-move.
- **Effort:** S to M. **Risk:** low. Same results, so no bump.
- **Confidence:** CONFIRMED for the shape; LIKELY for the time (callgrind on a two-army attack-move would tell).
- **Evidence:** in `foe_near` (gc_sim/src/lib.rs:4085-4170), every candidate that passes the distance check runs `(0..regs.alive.len()).filter(..).count()` (4143-4152): 1,536 slots. It happens for any regiment sent in a group (`issue_march` gives every order of two or more a brigade, main.rs:3946), every 5 ticks. The worst case is six players with 32 hunters: 38 looks a tick, 10 to 20 candidates each, about 0.4 to 1.2 million slot checks a tick.
- **Change:** build the count of attackers per foe and owner once at the top of `advance_orders`, and keep it right when a regiment is diverted inside the loop.
- **Verify:** golden replays unchanged; instruction count of a new "two brigades meet" bench scenario.

### SIM-CORE-9 · The state hash feeds xxh3 a few bytes at a time, twice, and blames the wrong system
- **Kind:** performance (and a debugging aid)
- **Payoff:** small to medium. Cheaper network ticks, and desync reports that point at the right system.
- **Effort:** S. **Risk:** low if the bytes and their order stay the same. The hash values do not change.
- **Confidence:** CONFIRMED for the shape; LIKELY for the time saved.
- **Evidence:**
  - Each value is its own `update` call of 1 to 8 bytes (gc_sim/src/hash.rs:14-42), about 200 a regiment.
  - Online it runs every 10 ticks, and the recorder does it twice: `state_hash()` and then `system_hashes()` (gc_replay/src/lib.rs:2034-2042).
  - The arm named `regiments` in `hash_system` (gc_sim/src/lib.rs:4888 on) also hashes stances, brigades, prisoners, camps, hamlets, sites, companies, the Titan, Shrines, Gut Fog and the siege, so a desync in any of them is reported as "regiments".
- **Change:** gather bytes in a buffer inside `StateHasher` and hash whole blocks. Take both answers from one walk over the world. Split the `regiments` arm into neighbouring entries of `SYSTEMS`, in the same order, so `state_hash` stays the same; the stored trail holds a length per entry.
- **Verify:** the determinism golden and all replays unchanged; instruction count of a hash.

### SIM-CORE-10 · Melee works out every man's place again for every blow
- **Kind:** performance
- **Payoff:** medium. The melee turn is the largest cost of a big battle, and this is its inner loop. It also makes room for SIM-CORE-1.
- **Effort:** M. **Risk:** medium: the rounding must stay the same to the bit.
- **Confidence:** LIKELY. A callgrind run of `field-8000pt-2v2` split by function would confirm it.
- **Evidence:** `slot_pos` (gc_sim/src/combat.rs:4479) looks up spacing, ranks and the sine and cosine of the facing for each man. `nearest_man` (4493) does so for all of the enemy's men, once per striker, so up to 32 x 32 a turn against a scattered regiment. The field battle costs 12.4 G instructions today against 7.5 G on 2026-10-24, with a median tick of 0.44 ms.
- **Change:** lay out both blocks once per melee turn into two arrays on the stack, using the same operations in the same order, and pass them to `strikers`, `duel`, `nearest_man` and `men_under`.
- **Verify:** golden hashes unchanged; the `field-8000pt-2v2` instruction count.

### SIM-CORE-11 · Many move orders on one tick make it spike
- **Kind:** performance
- **Payoff:** small to medium. Smoother ticks when armies are ordered about.
- **Effort:** M. **Risk:** low, if it finds the same places.
- **Confidence:** LIKELY. A per-stage time for the drill's worst tick would confirm it.
- **Evidence:** every move order runs `Combat::own_place` (gc_sim/src/combat.rs:2254-2396): one pass over 1,536 slots, then up to 49 places, each against up to 256 friends, with `nav.fits`, `steep` and `clear_line`. The drill orders 300 regiments at once and shows a worst tick of 12.7 ms against a median of 0.94 ms, and a p99 of 2.66 ms against the 2 ms budget (not gated on that runner).
- **Change:** build one list per owner of the friends that count, once per tick with orders in it, and update it as orders are applied. Stop the search of places once the nearest ring has a free one that nothing later can beat.
- **Verify:** golden hashes unchanged; drill p99 and maximum.

### SIM-CORE-12 · One blow, two formulas
- **Kind:** cleanup
- **Payoff:** medium. New melee rules land in one place, and heroes stop missing them.
- **Effort:** S to M. **Risk:** low as a refactor; closing the gaps would change rules.
- **Confidence:** CONFIRMED
- **Evidence:** the chain of side, charge, heart, room, ground, cover, disorder, surprise, generals and veterancy is written out in `after_move` (gc_sim/src/combat.rs:3123-3210) and again in `aimed_blow` (3605-3715). The second has no ladder or pike-against-ladder term, no siege engine rule and no shove.
- **Change:** one `blow_damage()` that both call, with the differences as named arguments. Decide on the ladder term for heroes separately. Do this before SIM-CORE-1's counters.
- **Verify:** golden hashes unchanged.

### SIM-CORE-13 · Loops run to the pool's capacity, not to the last regiment alive
- **Kind:** performance
- **Payoff:** small. Tens of microseconds a tick, most in small battles.
- **Effort:** S. **Risk:** low. Same results.
- **Confidence:** LIKELY (callgrind would tell)
- **Evidence:** 109 uses of `alive.len()` in `gc_sim`'s files, about 40 of them on every tick, over 1,536 slots. Real matches hold 150 to 260 regiments (`match_speed.log`). The free list hands out low slots first, so the living stay packed near the front.
- **Change:** keep `Regiments::high`, one past the highest slot alive, and loop to it. Leave out loops that also tidy dead slots.
- **Verify:** golden hashes unchanged; instruction counts.

### SIM-CORE-14 · Split `lib.rs` and `combat.rs` along the seams they already have
*Done, December 2026: `lib.rs` into thirteen files, `combat.rs` into `combat/`. Moves only.*

- **Kind:** cleanup
- **Payoff:** medium. Both are about 5,000 lines, and most rules PRs touch both.
- **Effort:** M. **Risk:** low if each step only moves code. No rules change.
- **Confidence:** CONFIRMED
- **Evidence and change** (line ranges at 4827c14):
  - `lib.rs` (5,075): 235-672 to `unit.rs`; 672-1350 to `command.rs`; public views 1633-2390, 4231-4285, 4599-4863 to `views.rs` (about 110 methods); 2398-2795 to `tick.rs`; 2796-3630 to `apply.rs`; 3632-3750 to `ground.rs`; 3752-3911 to `spawning.rs`; 3913-4228 (attack-move and queues) to `hunting.rs` or into `orders.rs`; 4288-4597 to `waters.rs`; 4866-5003 beside `hash.rs`. The struct and `World::new` stay.
  - `combat.rs` (4,957) into a folder: `block.rs` 352-565; `grid.rs` 1019-1440; `crowd.rs` 1442-1743 and 2157-2808; `contact.rs` 1745-2156; `push.rs` 2809-3015; `melee.rs` and `volleys.rs` from 3016-3450 and 3822-4060; `aimed.rs` 3452-3820; `round.rs` 4267-4432; `duel.rs` 4074-4265 and 4434-4666.
  - Do it before the work of SIM-CORE-1 and 12, one PR a file.
- **Verify:** golden hashes, and a diff that shows only moves.

### SIM-CORE-15 · `fork_region` is only used by tests
*Done, December 2026: deleted, with the regiment pool's writer and reader.*

- **Kind:** cleanup
- **Payoff:** small. Several hundred lines and a trap go away.
- **Effort:** S to M. **Risk:** low.
- **Confidence:** CONFIRMED
- **Evidence:** `World::fork_region` (gc_sim/src/fork.rs:227) is called only from `tests/fork.rs`, `tests/generals.rs` and `steer_tests.rs`. The AI uses `scratch` and `spawn_standing` (gc_ai/src/rehearsal.rs:141, 252, 289-291). It keeps copy code alive in regiments, vision, brigades, generals and steering, and it does not carry last tick's grid.
- **Change:** after SIM-CORE-5, delete it, turn its tests into clone tests, and correct docs/18.
- **Verify:** the build and the tests.

### SIM-CORE-16 · Documents that no longer match
- **Kind:** docs
- **Payoff:** small. **Effort:** S. **Risk:** low. **Confidence:** CONFIRMED
- **Evidence and change:**
  - docs/12:147 gives the grand battle as 0.05 ms p50, 0.3 ms p99 and 6.31 MB. It is 0.44 ms, 1.2 ms and 7.22 MB now (the container may differ, but the instruction count also rose from 7.5 G to 12.4 G).
  - docs/10:34 draws a sim thread that was never built; its tick list at 154 is out of date.
  - docs/05:245 (routers flee home), 274 to 276 (line of sight, friendly fire) and 311 to 323 (counters) read as built.
  - docs/03:105 says the Battering Ram only hits buildings. Outside a Siege it wounds soldiers and has no roof, because `set_engines` is called only from the Siege set-up (gc_sim/src/siege.rs:566-567). That is the owner's decision (docs/48:455-462, "The siege kit is Siege-only", approved 2026-12-05), but its two ability texts (data/rosters/ember_clans.ron:616-626) and the flag text "Harms only structures" do not say so.
  - A few doc comments sit on the wrong item: `mark_positions` and `off_slot` in regiments.rs, `like` and `untold` in combat.rs, `is_scratch` and `optional_worker` in lib.rs.

---

## Answers to the questions

**(a) What runs each tick.** The ordered list is in `map-sim-core.md`. The costly stages, with R = 1,536 slots: grid build O(R) plus the cells each block covers; crowding a quarter of the regiments a tick against near friends; route searches with a fixed budget; bodies O(men awake); melee a twentieth of the fighting regiments a tick, each up to men x men; volleys O(2,048 slots) plus those landing; vision a quarter of the regiments a tick against near foes. Two stages have a poor worst case: `own_place` (SIM-CORE-11) and `foe_near` (SIM-CORE-8).

**(b) What a snapshot would need.** In memory: only the derive (SIM-CORE-5). On disk or over the network: a writer and reader for some 35 parts that have only `hash_into`, among them the random streams, volleys, routes and their queue, terrain changes, vision, deployment, champions, generals, judge, brigades, heroes, the whole of Conquest and the siege. It would also need the state that is not hashed: the combat grid of the last tick, the order of the volley pool's free list, and the free list and three brigade arrays of `Regiments`. Weeks of work and a lasting tax on every new system. Playing the commands again does the same job (SIM-CORE-3), and rejoin works that way already.

**(c) Threads inside the tick.** Not worth it. The melee draws from one random stream and wounds at once, bodies push each other in sequence, and movement reads places already moved this tick. Safe to split by regiment: easing bodies, vision looks (once `Combat`'s `Cell` scratch, combat.rs:606-607, is per thread), and hashing by system. At a median of 0.3 to 1.3 ms the gain is a few tenths, against all of it from SIM-CORE-2. docs/10:50 agrees.

**(d) A renderer snapshot.** Feasible but the wrong cut; see SIM-CORE-2.

**(e) Splits.** SIM-CORE-14.

**(f) What feels thin beside Total War and Warcraft III,** given what the rules already allow. In order of play gained:
  1. Counters and unit abilities (SIM-CORE-1).
  2. Routing with a direction and a rally (SIM-CORE-6).
  3. Terror and flank support as morale sources. Morale has losses, winning, generals, flanks and ambush, but a regiment does not feel friends on both sides or a monster in front.
  4. Artillery as area fire with a minimum range and risk to friends. Today it is a longer bow.
  5. Direct fire that needs a clear line, so a front line can shield archers from crossbows and beams.
  6. Flying, which the anti-air units and towers of all four factions were drawn for.
  Field Battles also have no clock and no points to hold, which `roadmap-gaps.md` already lists.

## Checked and fine

- Attack-move losing its foes, plan entries leaking: an entry is given back on arrival, on a new order and on death.
- The 16-bit keys of the fine grid can collide; the distance check behind them handles it.
- Regiments met twice in a grid search: `foe_near` and the others tolerate it, `each_near` drops repeats.
- `led` being a tick old, zero morale for the undead, heroes' aimed blows rolling after everyone else's, a hero that falls on the same tick earning no experience: all on purpose and commented.
- `Plans`' free list order is not state: only contents are hashed, and indexes never decide anything.
- Dead slots' stale bodies and hit points are reset when a man or regiment takes the slot.
- Summons resolving last in the tick, so they do not take a dying regiment's slot too early.
- Overflow in the damage chain: the wide product is done in `u128`.
- The network loop reuses the recorder's hash (main.rs:7462), so it does not hash a third time.
- Ability text for the 24 hero abilities is tested against the simulation.
- No ammunition count, no fatigue, soldiers holding until bloodied: owner's decisions, not gaps.
- `RemoveRegiment`, `SpawnRegiment` and `TuneUnit` have no owner check in the simulation, but the host drops them from joiners and stamps every order with the joiner's own number (`is_player_order`, gc_net/src/lan.rs:1183-1190).
