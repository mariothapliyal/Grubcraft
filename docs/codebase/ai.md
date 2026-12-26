# Map: the computer players (`gc_ai` and its hosts)

For a developer new to the area. Design: docs/18-ai.md. Related: docs/29 item 8 (smarter generals), docs/39 (rivers), docs/47 (creeps, companies, frontier, Titan events), docs/48 (Sieges).

## The one idea to hold on to

A computer player is a player. A `Mind` reads the world through public views, decides, and hands back ordinary `PlayerCommand`s, the same ones a person's clicks make. The simulation knows nothing about minds. What follows from that:

- Minds run only on the host, or on the solo player's machine. The other machines receive their orders through the turns.
- Minds may use `f32`, allocate, and take their time. The simulation may not.
- Changing a mind never changes a golden replay (a replay records commands, not minds) and needs no `SIM_VERSION`, `FORMAT` or `PROTOCOL` bump. It does change balance tables, arena results and anything that plays a match with computer players.
- A mind may not cheat. It sees what its side sees and pays what a person pays. Levels differ in skill settings, never in resources.

## Who owns what

| Thing | Where | What it is |
|---|---|---|
| `Minds` | `gc_ai/src/lib.rs` | All computer players of a match, plus one shared `Terrain` (behind an `Arc`) and one full `Perception` |
| `Mind` | `gc_ai/src/lib.rs` | One player: `Knobs`, `Personality`, journal, random numbers, its own `Perception`, a `Captain` for Field Battles, and a `Realm` in Conquest |
| `Realm` | `conquest/mod.rs` | The Conquest half: `Steward` (economy), `Marshal` (army), `Sovereign` (strategy), and the reads of enemy builds |
| `Sense` | `conquest/mod.rs` | What every Conquest part is handed at each look: `&World`, the view, the kit, the terrain, the plan, the focus enemy. Borrowed for one tick |
| `Captain` | `captain/` | Fights one battle: doctrine, line, roles, posture |
| `Orders` and `Hands` | `orders.rs` | Turn wishes into commands, at a person's speed. `Hands` is the plainer one the economy uses (the Steward's files call it `Clicks`) |

The game builds the pieces that need baked data. `gc_game/src/conquest_ai.rs` makes a `Kit` (the faction's build menu and the map's starts) and the `Mind::conquest`. `gc_match` makes the Field Battle minds. `gc_match/src/cover.rs` seats a General mind for a person who dropped out of a network match and removes it when they return.

## One tick, start to end

1. The game calls `Minds::tick(&world, &mut commands)`. Offline this comes just before `World::tick`, so orders apply on that same tick. On a network host it comes after the step, and the orders go out as a turn, so they land one or two turns later.
2. Nothing happens while `world.deploying()`.
3. The shared `Terrain` catches up with cleared, burnt, soaked or frozen ground (`Terrain::follow`) and with fords that shut or opened (`read_water`).
4. The full `Perception` is captured. With fog or cover on, each mind also captures its own with `capture_for`, which holds only what its side sees plus where it last saw the rest.
5. Each `Mind::tick` runs in party order. A Conquest mind calls `Realm::tick`, then torches and stances. A Field mind (Warlord only) rehearses, then thinks with its Captain, then handles fire, stances, and hero casts.
6. Orders whose reaction time has passed are released into the command list.

Inside `Realm::tick`, in order: give up if hopeless, read enemy builds (levels that adapt), `Sovereign::think`, `Steward::think`, release economy orders, `Marshal::tick`.

How often each part really thinks (20 ticks a second):

| Part | Every |
|---|---|
| Captain | `Knobs::think_ticks`: 10 Recruit, 7 Veteran, 2 General, 4 Warlord |
| Marshal look (battles, lent parties) | 4 ticks |
| Marshal plan (`decide`) | 20 ticks |
| Steward | 10 ticks |
| Engineer (walls, bridges, dams, thicket) | 40 ticks |
| Sovereign | 60 ticks |
| River works 10 s, dams 30 s, thicket 90 s, Warlord rehearsals 10 s | |

The Conquest planners each keep a `Beat` (`conquest/beat.rs`) at their party's place in the round, counted from the match's start, so six minds never all plan on one tick, one seated in mid-match included. (The Engineer and the Steward's other slow planners run inside its think, so they keep its beat.) The Field Captain and the rehearsals are offset by party too.

`gc_ai::cost` times the slow planners by name (`timed(Planner::Ring, || ...)`); `match_speed` prints the slowest ticks and whose they were. Wrap a new whole-map search in it.

## Modules

**Seeing**
- `perception.rs`: `Perception` (regiments as `Seen`, camps, hostility, remembered enemies). It holds no buildings: Conquest code reads those from `world.structures()` through `spymaster` helpers that filter by `seen_by`. `subset` makes the small view a battle's Captain gets.
- `terrain.rs`: the mind's own ground grid at two cells a tile, with costs, `BLOCKED` and `FORD`. Whole-map helpers live here: `ground_near`, `is_on` and `cut_off` read the map's pieces of joined ground (`grounds.rs`), worked out once and again only after the ground changes, about 2 ms on a Large map (1,280 by 1,280 cells); `thicket_on_way` is a route search each time, about 4 ms.
- `hazards.rs`: gets regiments out of burning woods and out of fords and floodplains before a flood (`river::drowns` says where and when the water comes).
- `ground.rs`: scores places for a battle line (cover on the flanks, rise, shade). `river.rs`: flood crests against crossing time, and `RiverUse`, how much of the river a level plays.
- `reading.rs`: guesses an enemy commander's plan by running "shadow" Captains and seeing which moves like him.

**Fighting (both modes)**
- `captain/mod.rs`: the battle's state and `Captain::think`. `doctrine.rs`: which plan, and laying the line out. `posture.rs`: form, advance, hold, withdraw. `roles.rs`: what each regiment does by `Role`. `site.rs`: choosing ground, bridgeheads, waiting for floods. `ambush.rs`: hiding regiments in cover or behind hills. `team.rs`: several armies on one field. `hunt.rs`: chasing a beaten army, and looking for one out of sight.
- `estimator.rs`: a formula that says who wins a fight and by how much. A test holds it to calling at least 80 percent of drill battles.
- `rehearsal.rs`: the Warlord copies the battle into scratch worlds on worker threads and plays plans forward. Field Battles only.
- `stances.rs`, `casting.rs`, `firing.rs`: hold, skirmish, run, column and wedge; hero casts; burning woods an enemy stands in.
- `deployment.rs`, `army.rs`: Field Battle set-up and army presets.

**Hands**
- `orders.rs`: `Want` (a wish: regiment, `Act`, priority, group) and `Orders`, which turns wishes into commands.
- `difficulty.rs`: `Knobs` per level (battle skill). `personality.rs`: temper, from `data/ai/personalities.ron`.
- `journal.rs`, `lens.rs`: the last 64 decisions, and the picture the AI lens draws.

**Conquest strategy**
- `conquest/strategy.rs`: `Strategy` per level (economy, scouting, raids, pushes, forts) and the answers to scouted builds.
- `conquest/pace.rs`: `Pace` per level, what the player opposite meets: how fast it raises an army, when it first attacks, how big and how often. The same whatever the faction.
- `conquest/sovereign.rs`: which enemy first, and timing pushes. `conquest/spymaster.rs`: belief about enemy armies, odds against a base, enemy build reads.
- `conquest/opening.rs`: opening build orders, from `data/ai/openings.ron`. `conquest/kit.rs`: the faction's menu.

**Conquest army**
- `conquest/marshal.rs`: goals (`Gather`, `Attack`, `Aid`, `Defend`, `Heart`, `Seep`, `Withdraw`), the one battle under way, the guard that meets a raid. `marshal/`: `aims.rs` (what to attack and with what odds), `siege.rs`, `wall_men.rs`, `heart.rs`, `threat.rs`, `mending.rs` (refilling), `answer.rs` (allies' calls).
- `conquest/calls.rs` and `conquest/marshal/answer.rs`: an ally's pings (`Minds::hear`), weighed and answered, and what it tells its allies (`Minds::words`).
- `conquest/withdraw.rs`: when a fight is lost, and who is told what on the way home.
- Parties the Marshal lends out, each its own file: `scout.rs` (one fast regiment looks at starts), `raider.rs` (two fast regiments hunt workers, Warlord only), `creeper.rs` (clears creep camps or sacks a hamlet), `pilgrim.rs` (takes Shrines, pays hermits), `saboteurs.rs` (two fast regiments break a dam or fill in the head of a moat). `fordwatch.rs` holds a march short of a ford a flood will reach; `loads.rs` takes out of a wave what a high ford or thick ice won't bear; `crossings.rs` moves the rally point behind a crossing a dam or the frost has opened; `moats.rs` gets an attack over a moat; `floodland.rs` reads which land a flood would reach past the walls and banks.

**Conquest economy**
- `conquest/steward.rs` and `steward/`: `workers.rs`, `caravans.rs`, `building.rs`, `growing.rs` (expanding, tiers), `training.rs`; `steward/study.rs` picks what to research. `conquest/placing.rs`: where a building goes.
- `steward/engineer.rs`: stakes, barricades, traps, the town wall, bridges and thicket paths. `ringwork.rs` finds the cheapest wall ring as a minimum cut.
- `storm.rs` says who climbs an enemy wall, who waits and who knocks where; `wallwatch.rs` holds its own: posts behind holes, retaking a stretch, falling back; `walls.rs` is what both read (pieces, holes, what can be reached). `steward/wallwork.rs` mends walls and bars holes.
- `steward/damwork.rs`, `riverwork.rs`, `bridgework.rs`: dams and spillways; rafts and felled wood sent at enemy bridges, bracing its own; clearing jams and mending decks. `damsites.rs` picks where to dam and mends a broken dam, `dikework.rs` raises walls and banks against floods, `moatwork.rs` digs the moat before the gate.
- `steward/heroes.rs`, `companies.rs`, `ransom.rs`, `envoy.rs`, `frontier.rs`: heroes and shops, mercenaries, prisoners, hamlet trade, caches and scars.
- `steward/meters.rs`: Brood evolutions and Concord contracts. `steward/powers.rs`: the Clans' and the Choir's meter powers. `steward/chords.rs`: where a Resonator makes a chord.
- `steward/shelter.rs`: workers run from raiders. `steward/watch.rs`: towers aimed together, gates locked.
- `steward/siegework.rs`: the war chest, ramps and repairs in a Siege.

## Things that must stay true

- **No influence on the sim.** Never add a mind-only path into `gc_sim`. If a mind needs to know something, add a public view that a person's screen could show too.
- **Fairness.** Read regiments through `Perception`, and enemy buildings through the `spymaster` helpers. `world.structures()` holds everybody's buildings, so filter by `seen_by`.
- **Same seed, same match.** Tests replay matches and expect equal results. Use the mind's own `rng`, iterate in handle or party order, and never let wall-clock time decide anything outside `live` mode.
- **Rehearsals:** in tests the answer is waited for at a fixed due tick. `Minds::live()` (the real game) takes a late answer late, so a slow machine does not stall. Any new background work should follow the same pattern.
- **Scratch worlds** carry no Conquest state (no buildings, no economy). This is why a rehearsal cannot be used in Conquest today.
- **Budgets:** 2 ms average a tick for each mind and 16 MB each (docs/12). The six-hourly batch fails a match in which the minds took over 60 ms on any one tick (`MATCH_CEILING`); nothing checks the average or the memory.

## Orders: how a wish becomes a command

- Deciding costs attention, which refills at the level's orders a minute. Conquest splits it 40 percent economy (`Hands`) and 60 percent army (`Marshal`'s `Orders`). The `Mind`'s own `Orders` (torches, stances) holds a third purse of its own.
- Every order leaves after the level's reaction time. Until it lands, the world looks as if nothing was asked. Lists such as `laying`, `sent`, `busy` and `mends` in the Steward exist only to stop it asking twice.
- `Orders::decide` drops a wish that matches the last order sent (moves within 2.5 tiles, facings within about 10 degrees), and sends it again if the regiment plainly is not doing it.
- Wishes in the same nonzero `group` cost one order. Use `attack_group` and the brigade groups.
- Wishes at `ROUTINE` priority or below wait when attention is short. Urgent things need a higher priority.
- `Orders::forget_landed` drops the memory of an order that already landed, so a regiment that stopped short (a storm called off, say) can be told again.

## Where to make common changes

| Change | Go to |
|---|---|
| Make a level faster, sharper or sloppier in battle | `Difficulty::knobs` in `difficulty.rs` |
| Change how a level plays its economy, raids or forts | `Strategy::of` in `conquest/strategy.rs` |
| New opening or temper | `data/ai/openings.ron`, `data/ai/personalities.ron` (built into the program) |
| New building the AI should use | give it a `Role` in the baked data, reach it through `Kit::works` or `Kit::building`, then a rule in the Steward or a `steward/` file |
| New unit | usually nothing: the mix goes by class. A new class of behaviour goes in `Class::of` and `Steward::mix` |
| New regiment order | a variant of `Act` in `orders.rs`, mapped to its command and to "is it being done" |
| New errand for a few regiments | copy the shape of `pilgrim.rs`: `update` picks and recalls, `steer` pushes wishes, `regiments` lists who is lent, and the Marshal's `lent` leaves them out of the army |
| New faction power | `steward/powers.rs` (Honor, Resonance) or `steward/meters.rs` (Tithe), through `World::powers`, `World::can_use_power` and `Command::UsePower` |
| A new line in the AI lens | `lens.rs` and the `lens` lists on `Marshal`, `Steward` and `Sovereign` |

## Gotchas that cost time

- The Marshal strips its own wishes for every regiment inside the battle's view (60 tiles round the enemy) and leaves them to the Captain. A plan made in `decide` therefore does nothing to troops near a fight. A retreat works because `Goal::Withdraw` takes the regiments out of the battle first (`passes_by`), as it does a guard on its way to a raid.
- The battle's Captain sees regiments, and towers since 2026-12-23 (`Perception::towers`). It does not know about walls or other buildings. So those the Marshal's `wallwatch` has in hand are kept out of its battle.
- Conquest marches are plain moves on purpose, not attack-moves: troops that stop for everything on the way never arrive. `march` takes `hunt` for the few that should.
- `Ledger::saving` is a single purse. Whatever saves first in the Steward's order (heroes, company, dam, building, tier) starves what comes later. Moving a call in `Steward::think` changes the balance of whole matches.
- Conquest forces `team_play` off for the Captain. The "let two others fight first" rules are for Field Battles.
- `Terrain::ground_near` on an open plane returns `None`, not "everything".
- `line_fits` on a bridge or dam costs about 50 us. It is fine once; a search that asks it hundreds of times has to spread them over its thinks, as the bridge's does (`Crossing`), and still act on the plan it has meanwhile, or the bank is taken before it is done.
- Bridges are drawn whole or refused. Walls lay what fits.
- `World` is not `Sync` (two `Cell` fields in `Combat`), so a mind cannot hold `&World` on another thread.
- A `Mind`'s planners each take their first look in the first three seconds of a match, on their party's beat. A mind seated by `cover` makes the same first looks in mid-match, over a side that may already have a bridge, a dam or a wall.

## Tests and what they guard

- `gc_ai/tests/drills.rs`: small set battles with one right answer (hold the ford, use the hill, do not chase). The best place for a new battle behaviour.
- `gc_ai/tests/versus.rs`: levels against each other and against `ChargeBot` on a flat field, equal armies. Also: the same battle twice is identical, and no mind ever steers a hero by hand. Hand-run sweeps and knob studies are here too.
- `gc_ai/tests/estimator.rs`: the estimator against real battles. `ambush.rs`, `ridge.rs`, `fire.rs`, `weather.rs`, `waterways.rs`, `cleared_ground.rs`: one subject each.
- `gc_ai/tests/placing.rs`: every spot picked is legal and never walls workers in.
- `gc_game/src/conquest_ai.rs`: whole Conquest matches. CI runs the tests named `ai_only...` in release (the filter is the name, so the name matters). Hand-run measuring tools: `conquest_ai_watch` (trace one match), `conquest_arena` (level against level), `tier_survey` (tier and finish times), `level_survey` (what a level does to the player opposite: army, first attack, works; `SURVEY_MIRROR=1 SURVEY_YARDSTICK=2 SURVEY_LEVELS=3` plays Warlords against Generals of the same faction), `match_speed` (cost a tick).
- `gc_game/src/balance_gate.rs`: the balance tournament between factions, in the batch run and on PRs that touch balance paths. `field_balance.rs`: the Field Battle table on full rosters, by hand.
- Unit tests sit beside the code in `strategy`, `ringwork`, `terrain`, `ground`, `orders`, `estimator`, `placing`, `scout`, `raider`, `fordwatch`, `hazards`, `river`, `engineer`, `meters`, `casting`, `withdraw`, `powers`, `chords` and `watch`. The Marshal has five small ones; the Sovereign and the Spymaster have none.
- Not guarded on a PR: time a tick (the batch holds the worst to a ceiling). Not guarded at all: Conquest strength between levels, troops in burning woods in Conquest. The `ai-home` stress scenario stages the powers, towers, gate and workers; `ai_only_a_beaten_army_gets_home` counts who gets home.

## Handy runs (release builds)

- Watch one match think: `AI_MAP=2 AI_FACTIONS=01 AI_TRACE=1 cargo test --release -p gc_game conquest_ai_watch -- --ignored --nocapture`
- Compare levels: `AI_A=General AI_B=Veteran AI_GAMES=48 cargo test --release -p gc_game conquest_arena -- --ignored --nocapture`
- Measure cost: `MATCH_PLAYERS=6 cargo test --release -p gc_game match_speed -- --ignored --nocapture`
- Trace one drill: `AI_TRACE=1 cargo test -p gc_ai --test drills <name> -- --nocapture`
