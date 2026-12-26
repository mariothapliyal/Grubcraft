# Findings: movement, pathfinding and sight (`sim-move`)

Read at commit 4827c14. Nothing was built or run, so every time quoted is one the repo's own docs
record; anything I worked out myself says so. All paths are under `crates/gc_sim/src` unless given.

## Top 5

1. **SIM-MOVE-1. Chases never look for a new way.** The code that should refresh a route when the
   quarry has moved 3 tiles can never fire. A chaser walks the whole old route to where its foe was,
   and one that ended up at a wall stays there after the foe has left. Bug, small fix.
2. **SIM-MOVE-2. Gate swings and new buildings are the simulation's worst spikes.** Six-player p99 is
   6.48 ms against a 5 ms budget, worst tick 16.6 ms. Keep sector links between ticks, stop copying
   the whole portal graph, use a faster queue. No change to play.
3. **SIM-MOVE-3. Sight on tile grids with hills that block it.** Replaces the costliest search of a
   big match and adds the one planned ambush rule that is missing (dead ground behind ridges).
4. **SIM-MOVE-4. Attack-moves turn aside for foes they cannot reach**, and stand at the wall.
5. **SIM-MOVE-5. Attack-move quietly stops working past 32 regiments.** A Grand Battle army can
   hold more than twice that.

---

### SIM-MOVE-1 · A chase never looks for a new way

- **Kind:** bug
- **Payoff:** big. Every attack order and attack-move that has to go round something uses this.
- **Effort** S to M, **risk** low to medium. Changes play: yes (`SIM_VERSION`, goldens).
- **Confidence:** CONFIRMED by tracing. Not reproduced in a run.
- **Evidence:**
  - `combat.rs:2055` sets a chaser's target to its quarry's position every tick.
  - `nav.rs:1726-1745` (`Nav::plan`) measures how far the target is from `self.goal[i]`, and within
    `RETARGET` (3 tiles) then writes `self.goal[i] = t`. So the distance is always one tick's walk
    and never adds up. `nav.rs:147-149`, the field's own doc (`nav.rs:1157`) and docs/10 all say it is
    measured from the target the route was *found for*.
  - On a `Waypoints` route only the last waypoint follows the quarry (`nav.rs:1735`). The chaser
    walks every earlier waypoint of the old route, even with the foe in plain sight.
  - When the quarry stood where the chaser cannot go (behind a shut wall), `find` ends the route at
    the nearest ground it can reach (`nav.rs:2138-2142`) and does not mark it partial. Then
    `way[last] != goal`, so not even the last waypoint follows. The chaser arrives, its target is
    cleared (`regiments.rs:2606`), set again next tick, and the same finished route is kept. It
    stands there for as long as it sees the foe, wherever the foe goes.
  - What does free it, and why this can be missed: a new order, contact, a jump of over 3 tiles, or
    a grid change near its route (`reroute_near`), so a foe leaving by a gate close by does wake it.
  - `Route::Failed` and partial routes do not overwrite the goal, so they behave as documented.
  - Tests: `tests/pathfinding.rs:315` chases a foe that stands still. None has one that keeps moving.
- **Change:** keep the target the route was found for (a new per-slot field, hashed with the route)
  and measure drift from that. For a chaser that drifted, look every 10 ticks, staggered by slot: in
  plain sight go `Direct`, else queue `Rerouting` so it keeps walking. Do not do it every tick: 100
  chasers searching at once would fill the budget (about 5,000 units a route, see SIM-MOVE-8).
- **Verify:** new tests: a quarry that walks 30 tiles round a wall; a quarry that leaves a walled
  yard on the far side. Then `gc_bench` `field-8000pt-2v2` (everyone attacks) and `drill`.

### SIM-MOVE-2 · Make gate swings and new buildings cheap

- **Kind:** performance
- **Payoff:** big. The only part of the simulation known to be over its budget.
- **Effort** M for a and b, L with c and d. **Risk** medium. Changes play: no, if link costs stay
  bit-identical (they do for a to c).
- **Confidence:** the path and counts are CONFIRMED. How the time splits is LIKELY: a callgrind run
  of the `gated-towns` stress scenario would settle it, and should come first.
- **What the docs measured:** six Generals p99 6.48 ms, worst 16.6 ms (docs/perf-log.md,
  2026-11-20; budget 5 ms). A swing tick 8.7 ms typical, 18 to 21 ms slowest (docs/40). A building
  7.2 ms typical and 13.6 ms worst on a 768-tile map, "mostly the searches in the sectors round it".
  The scenario has six identical towns and times whole ticks, so 8.7 ms may cover several swings
  at once; the time for one swing is not known.
- **Evidence, for each change on each grid** (`nav_reblock.rs:383-404`, `778-825`):
  - An Auto gate changes every grid but its owner's (`gates.rs:131-150`), so up to five in a
    six-player match. A building changes all of them.
  - Clearance over the change and 33 cells each side: about 4,900 cells, two sweeps.
  - Areas: the box is split into pieces up to four times. A gate in a closed town wall joins or cuts
    two areas, so `renumber_near` gives up and the floods of `renumber_far` walk the town.
  - Each dirty sector is searched from each of its portals but one (`nav.rs:2735-2779`): about 7
    searches of up to 1,024 cells with a binary heap. The result is shared between grids in the same
    change, then thrown away (`nav_reblock.rs:391`).
  - `relink` (`nav_reblock.rs:1362-1405`) rebuilds and copies *every* link on the map, and
    `place_portals` (`nav.rs:2571`) rebuilds every node list. My count for open ground: 18,000 nodes
    and 144,000 links on a 768-tile map, against about 60 in each sector that changed. Once for every grid.
- **Change, in order:**
  a. Keep `Search::linked` between ticks as a small fixed cache (say 256 sectors, least recently
     used, about 4.5 KB each, 1.1 MB, big maps only). A gate only ever goes between two states, so after
     its first open and shut no swing searches a sector again.
  b. In `Search::reach`, replace the binary heap by a radix or bucket queue. Only costs are read from
     it, never parents, so results cannot differ. Leave `Search::sector` alone: its ties decide
     routes. This also helps every building and map loading.
  c. Hold links in blocks, one a sector, shared between grids like the cells are. A change then
     replaces one to four blocks and copies nothing else.
  d. Apply all of a tick's swings together, as `set_built_all` does for buildings.
- **Estimate (mine):** on a 768-tile map a swing should drop to clearance, areas and a few blocks,
  roughly a third to a fifth of today, and a building to about half with b alone.
- **Verify:** the `nav_reblock.rs` tests that compare with a fresh grid; all goldens unchanged;
  `gated-towns` and `match_speed` with six players. Print the time per swing, not per tick.

### SIM-MOVE-3 · Sight kept on tile grids, and hills that block it

- **Kind:** performance and mechanic
- **Payoff:** big. Scouting, ridges and reverse slopes start to matter, and fog gets cheaper.
- **Effort** L, **risk** medium. Changes play: yes.
- **Confidence:** CONFIRMED that it is planned and not built (docs/20 "Fog of war and line of sight",
  docs/10 "line of sight is still to come", roadmap-gaps row "Line of sight and dead ground").
  `vision.rs:99-104` calls today's way "a stopgap". Costs below are my estimates.
- **Today:** each regiment searches 32 tiles round itself through the hash every 4 ticks
  (`vision.rs:939-988`), and all buildings are collected, copied and sorted every tick
  (`vision.rs:504-536`, `991-1015`). In `conquest-6p`, p50 was 0.87 ms with fog and 0.44 ms without
  when last compared (docs/perf-log.md, 2026-10-17).
- **Change:** a grid of 2-tile cells, a count per party of who sees each cell. A regiment stamps its
  disc (797 cells) only when it crosses into a new cell, buildings only when they rise or fall. "Is
  this regiment seen" becomes one look-up. For hills, cast the disc ring by ring from the centre,
  keeping the steepest slope so far, and store the result as bits (100 bytes a regiment) so it can be
  taken back exactly.
- **Cost:** 600 regiments at 3 tiles a second cross about 45 cells a tick. At about 3 microseconds a
  cast that is 0.13 ms a tick, hills included, against roughly 0.4 ms today without them.
- **Watch for:** sight is edge to edge today (docs/20); a grid makes it cell to cell, so ranges shift
  by up to 2 tiles and `tests/fog.rs` needs new numbers. Keep cover and spotting (`near`) as they are.
  `gc_game/src/fog.rs` and the minimap should then read this grid rather than `World::sight` circles,
  or the picture and the rules will disagree behind hills. (Done another way: lines of sight between
  blocks, see docs/20; the picture reads `World::looks`.)
- **Verify:** `tests/fog.rs`, a new ridge test, `conquest-6p` with and without `--no-fog`, and a
  balance batch (bows shoot at what a side sees).

### SIM-MOVE-4 · Attack-moves turn aside for foes they cannot reach

- **Kind:** quality
- **Payoff:** medium to big. An army sent past an enemy town sheds regiments at its walls.
- **Effort** S, **risk** low. Changes play: yes.
- **Confidence:** CONFIRMED.
- **Evidence:** `foe_near` checks sight and distance in its normal look; only the wider look tests the
  ground (`lib.rs:4134-4142`). `charge_at` (`lib.rs:3984`) has no check either. The regiment then
  stands at the wall as in SIM-MOVE-1. `brigades.rs:505-507` describes such a regiment, and
  `tests/brigades.rs:406` walls a foe in, waits for one to turn aside, and checks only that *the rest*
  go on. Doc 42 lists "sight and distance only" as a limit, not as a choice.
- **Change:** skip a foe whose cell is in another walking area, unless the regiment's own bows reach
  it. Areas are already kept up to date, so it is one comparison a candidate. Also end the detour
  when the way to the foe shuts, so the march goes on.
- **Verify:** extend the brigade test so that all four arrive; stress `siege-*` and `gate`.

### SIM-MOVE-5 · Attack-move stops working past 32 regiments

- **Kind:** quality
- **Payoff:** medium. Big armies are where attack-move matters most.
- **Effort** S, **risk** low. Changes play: yes (only for armies past the limit).
- **Confidence:** CONFIRMED. The limit is deliberate and in docs/quick-reference.md; the silence is
  the problem.
- **Evidence:** `PLANS_EACH` is 32 (`orders.rs:41`). `fresh` and `on_hunt` drop the "no room" answer
  (`regiments.rs:1220`, `1228`), so regiment 33 onward marches plainly past the enemy. The game warns
  for drawn roads only (`gc_game/src/main.rs:4084`). The recorded 8,000-point battle has 276
  regiments in four armies, about 69 each. A brigade also holds only 64 (`brigades.rs:40`).
- **Change:** raise it to 96. My estimate is about 150 bytes a plan, so 8 parties cost about 75 KB
  more, and the grand battle has 0.8 MB of its 8 MB heap budget left. At the least, say so on screen.
- **Verify:** `orders.rs` unit test, sim heap in `field-8000pt-2v2`.

### SIM-MOVE-6 · Blocks stop dead to turn almost everywhere in a base

- **Kind:** quality
- **Payoff:** medium. It is the "why is it just standing there" moment after an order to the side.
- **Effort** M, **risk** medium. Changes play: yes.
- **Confidence:** CONFIRMED rule; how often it bites in real matches is LIKELY.
- **Evidence:** `regiments.rs:2440`: more than 45 degrees off its way, a block stands and turns if
  anything blocked is within 10 tiles (`OPEN_GROUND`), the map's edge and any lone building included.
  In the open it would march at half pace meanwhile. 26 of the 85 turn rates in `data/` are 50 degrees
  a second or less, so 90 degrees to the side is about 1 to 1.5 seconds of standing.
  `tests/order_response.rs` checks "to the side moves off at once" only on an open plane.
- **Do not simply drop the rule:** doc 42 tried. Twelve regiments arrived in 57.3 s instead of 58.6 s,
  but two scenarios with 48 and 24 regiments at a Gate failed.
- **Change:** ask what the rule is for. Square up only if the block would have to narrow within the
  next few tiles of its way (`Nav::room_across` ahead, against its frontage). A house 9 tiles to the
  side then no longer matters.
- **Verify:** the two gate scenarios, the 42 marches, and `order_response` cases beside one building.

### SIM-MOVE-7 · Big bodies walk through gaps narrower than they are

- **Kind:** quality
- **Payoff:** medium. A 3.5-tile Colossus Maw sliding between two houses a tile apart looks broken.
- **Effort** M, **risk** medium. Changes play: yes.
- **Confidence:** CONFIRMED that nothing prevents it; how often is LIKELY.
- **Evidence:** any cell half a tile from a wall is walkable for every regiment (`CLEARANCE` 1;
  `Nav::blocks`, `nav.rs:1956`). A line regiment then drops files (`squeeze`), but a single body has none to
  drop. The berth only raises the price: for a berth of 5 cells in a one-tile alley, 42 a cell against
  10 in the open. My sum: a house 3 tiles deep costs the same as a 10-tile detour. The Colossus Maw,
  Mausoleum Engine, Insolvent and Monolith are 3.5 to 4 tiles wide by their spacing in `data/`; a gate
  is 3. `gc_game/src/clearance.rs` checks gates and bridges, not gaps between buildings.
- **Change:** for bodies that cannot narrow, price cells tighter than their width far higher (not
  shut, so nobody is ever stranded), and mark each portal link with the least room along it so the
  portal search sees it too.
- **Verify:** a town street test with a Maw; `brigade-big-gate`; the clearance test.

### SIM-MOVE-8 · A cheaper route search

- **Kind:** performance
- **Payoff:** small today, medium once SIM-MOVE-1 adds searches. Route search is about 4% of a drill
  tick, and doc 42 set faster search aside for that reason ("little to win until something else makes
  searches dearer"). What it buys is shorter waits on big maps.
- **Effort** M, **risk** medium. Changes play: yes (which tick a route arrives in, and small shifts).
- **Confidence:** CONFIRMED steps; gains LIKELY (add counters per step to `pathing-storm` first).
- **What a route costs now:** from docs/12, 120 routes in 29 ticks of 20,000 units is about 4,800 units
  each, and 360 on a 768-tile map in 54 ticks of 64,000 about 9,600. That is 0.1 and 0.2 ms.

  | Step | Work | Note |
  |---|---|---|
  | Straight line | 1 a cell, done twice | `plan` (`nav.rs:1751`), then `find` again (`nav.rs:2160`) |
  | Link start and goal | about 8 lines, or one whole sector | `nav.rs:999` |
  | Portal A* | 4 a pop, whatever it relaxes | about 8 links each; the estimate divides twice each time (`nav.rs:1053`) |
  | Fill 16 legs | 4 a pop, up to 1,024 cells a leg | only legs that are not straight |
  | Smooth | about 48 a cell of a cell-by-cell chain | `nav.rs:2408-2424` tests every cell from the anchor again |
  | Tighten, slide | small | |

- **Change, best value first:**
  a. Smooth by doubling the reach, then halving back: about 8 to 10 times less (256 cells: 12,200
     units now, 1,200 then, counted from the code's own prices).
  b. Drop the loop that only pays for work no longer done (`nav.rs:2463-2467`), when the version moves
     anyway.
  c. Keep filled legs in a small cache by portal pair and berth, cleared for a sector when it changes.
     Regiments of one army sent one by one fill the same legs today; `lend` hides the wait only.
  d. Landmark tables (8 landmarks, two bytes a node, about 300 KB on a 768-tile map) for the portal
     A*. Worth it only if the counters show portal pops matter. Any opened ground (a gate, a bridge)
     breaks the bound, so they must be built with every door open. I would not start here.
- **Verify:** `pathing-storm`, `big-storm`, and the 42 marches for route quality.

### SIM-MOVE-9 · Loops over 1,536 slots whatever the army

- **Kind:** performance
- **Payoff:** small to medium. It lowers the floor of every tick, most on slow machines.
- **Effort** S to M, **risk** low. Changes play: no.
- **Confidence:** CONFIRMED counts; the gain is my estimate, about 0.1 ms a tick with 200 regiments.
- **Evidence:** 109 uses of `alive.len()` in `gc_sim/src`, 23 of them in `combat.rs`. Matches use the
  default 1,536 (`lib.rs:228`, `gc_game/src/main.rs:2377`). Some are nested: each Auto gate scans all
  slots every tick (`gates.rs:131`), each live brigade does (`brigades.rs:849`), `foe_near` does for
  every foe that would win (`lib.rs:4148`), `own_place` once a call (`combat.rs:2298`).
- **Change:** keep the highest slot ever used and loop to that (slots are handed out from 0 and used
  again, so it stays near the most alive at once). For gates, ask the spatial hash.
- **Verify:** all goldens unchanged; `drill` and `conquest-6p` instruction counts.

### SIM-MOVE-10 · Tests and gates that are missing

- **Kind:** test/CI
- **Payoff:** medium. SIM-MOVE-1 stood because nothing covers it.
- **Effort** M, **risk** low. Changes play: no.
- **Confidence:** CONFIRMED.
- **Change:** a moving quarry; a foe behind a wall; a wide body at a narrow gap; an order to the side
  beside a building. Turn `gc_map/tests/marches.rs` (today "a report, not a gate (yet)") into a batch
  check that fails when twelve regiments arrive more than 5% later. Report `gated-towns` per swing.

### SIM-MOVE-11 · File splits and small upkeep
*Done, December 2026, with the comments and docs/10. Left: `nav.rs`, `nav_reblock.rs` and `GREED`, which wait for a change to those files.*

- **Kind:** cleanup and docs
- **Payoff:** small to medium. **Effort** M in all, **risk** low. Changes play: no.
- **Confidence:** CONFIRMED.
- **Splits along lines the code already has:**
  - `combat.rs` (4,957 lines): lines 1093 to 2800 are the spatial hash and crowding, not fighting.
    Move to `spatial.rs` and `crowding.rs`. Best split of the lot.
  - `nav.rs` (2,785): `nav/grid.rs`, `nav/search.rs`, `nav/smooth.rs`, `nav/build.rs`, routes stay.
  - `nav_reblock.rs` (2,062): areas (`Areas`, `renumber_*`, `race`) apart from the change itself.
  - `regiments.rs` (3,347): `step_movement`, `squeeze` and `step_steered` to `marching.rs`.
  - `brigades.rs` (2,096): track, `pack` and `steer`.
- **Doc comments on the wrong function:** `regiments.rs:1456` (belongs to `marching`, 1525),
  `combat.rs:887` (belongs to `untold`, 896), `lib.rs:4603` (belongs to `flood`).
- **Wrong numbers in comments:** `steering.rs:81` says a dodge costs 20, it is 30; `steering.rs:41` says
  0.8 s between light blows, 12 ticks is 0.6 s.
- **docs/10:** the flow-field bullets under Pathfinding describe a design that was replaced on
  purpose. Move them below as history.
- `GREED` is 4 of 4 (`nav.rs:169`), so it does nothing. Remove it.

---

## Checked and fine

- **Burning woods.** I expected a grid change on nearly every tick. Tiles catch only on whole seconds
  and burn for whole seconds, so in dry weather they burn out together, once a second (`fire.rs:300-385`).
- **The A* estimate** is never too high: no price is below open ground's 10.
- **Heap limits** in the searches cannot drop a push that matters; the room covers every link.
- **Scratch worlds** search exactly as the match does (heap room is stored in the grid).
- **Rerouting** near a change keeps regiments walking; those waiting are rightly skipped.
- **Brigade slots** used again after a death are caught by the generation check.
- **Allocation** in ticks where the ground changes is allowed and documented.
- **Steered heroes:** the side table is small, hashed only while in use, and goes through the same
  `slide` and `blocks` as everyone.
- **The first leg of a route is priced as open ground**, even over a ford or woods (`Search::link`,
  `nav.rs:999`), and a target in plain sight is walked to straight whatever lies between. It looks
  like a bug, but pricing both by the ground was tried over the 42 marches and changed nothing
  beyond noise (doc 42, stage 6). Those marches were about woods; fords cost more, if anyone returns.
- **Not proposed again:** taking turns at a passage (measured slower, doc 42 stage 3), filing brigades
  round double-backs (two cures tried), flow fields, and soldiers walking round trees (stage 5, with
  Mario as part of option C).
