# Map: movement, pathfinding and sight (`sim-move`)

How a regiment gets from an order to a step, in `crates/gc_sim/src`. Everything here is
deterministic fixed-point code (`Fx` 16.16, `FxVec2`, `Angle` as a u16 turn) run at 20 ticks a
second on every peer. No floats, no clock, no hash-map iteration.

## The short version

1. A `Command` (or a queued step) sets `regs.target[i]`.
2. `Combat::before_move` files every regiment in a spatial hash and may change the target
   (chases, going round, making way, taking a free place).
3. `Brigades::step` rewrites the target of every regiment that marches in a group.
4. `Nav::plan` notices the target and finds a route, within a work budget.
5. `Regiments::step_movement` turns, narrows, waits, slides and steps the block.
6. `Vision::update` works out who sees whom, and ends chases of what is no longer seen.

The simulation moves blocks (regiments). Soldiers on screen are drawn by `gc_game` puppets, and
near a fight by `bodies.rs`. A regiment is a rectangle: centre, facing, files wide, ranks deep.

## Files

| File | What it is for |
|---|---|
| `nav.rs` | Routes per regiment (`Nav`): asking, queueing, lending, following, and what ground costs (`price`) |
| `nav/grid.rs` | The walking grid (`Grid`): costs, clearance, sight lines, portals |
| `nav/search.rs` | Searches over the portals and inside a sector (`Search`), and `find`, a whole route |
| `nav/smoothing.rs` | Pulling a route tight: `tighten`, `smooth` |
| `nav/room.rs` | How much room there is at a point, and where a block fits (`Nav::fits`, `Nav::settle`) |
| `nav/cells.rs` | `Cells<T>`: a grid layer in runs of 4,096 cells shared by `Arc` until written |
| `nav/reblock.rs` | Changing the grid in a match: buildings, gates, floods, bridges, frost, burnt woods; the areas are in `reblock/areas.rs`, the portals and links in `reblock/links.rs` |
| `nav/sector.rs` | The costs between a sector's portals (`SectorSearch`), which the links are made of: straight off over plain ground, else a search with a ring of buckets |
| `gates.rs` | Gate settings, and opening and shutting doors each tick |
| `brigades.rs` | Regiments ordered together marching as one body along one track (`brigades/track.rs`), packed (`pack.rs`) and kept at their places (`steer.rs`) |
| `formation.rs` | Block sizes, soldier slots, plain group moves (`group_move`) |
| `arrange.rs` | Shaped group orders: Line, Deep, Hammer, Square, saved shapes, locked armies (`Army`) |
| `orders.rs` | Queued steps and attack-moves (`Plan`, `Queue`, the shared `Plans` pool) |
| `regiments.rs`, `regiments/marching.rs` | The regiment pool; `step_movement`, `squeeze`, `step_steered` |
| `combat/grid.rs`, `combat/crowd.rs` | The spatial hash, and all the crowding rules (see below) |
| `steering.rs` | A hero the player steers by hand (doc 46): records, stamina, dodges, guards |
| `terrain.rs` | Heights, footing, woods, water: pace, slope, drift, cover |
| `vision.rs` | Hiding, spotting, ambushes, darkness, fog of war |
| `fork.rs` | Scratch worlds for the AI's rehearsals; they share the grids |
| `tick.rs`, `hunting.rs`, `ground_change.rs` | `World::tick` (the order of everything); `march`, `advance_orders`, `foe_near`; `change_ground` |

`arrange.rs` and `formation.rs::group_move` never run inside a tick. They are pure functions the
game and the AI call to turn "these regiments, there, this shape" into one command a regiment.
All peers only ever see the commands.

## Order of a tick (the part that moves things)

`World::tick` in `tick.rs`:

1. Expired summons, then `steering.prune`, then the commands.
2. `advance_orders`: attack-moves look for a foe (`foe_near`), finished regiments pop the next step.
3. Sky, soak, rivers and seasons (once a second); these may change the grid. While armies deploy
   the tick ends here.
4. `Combat::before_move`: rebuild the spatial hash, crowding looks, contacts, charges, chase targets.
5. `Steering::drive_all`: what each hand-steered hero does.
6. `Combat::push_lines`: winners press, losers give ground.
7. `Brigades::step`, then `Nav::plan`, then `Combat::mark_holders`.
8. `Regiments::step_movement`.
9. Bodies, fires, fords, `Combat::after_move` (blows and volleys), towers, Conquest (this is where
   `work_gates` runs and buildings change the grid), morale, champions.
10. `Vision::update`, then the verdict.

So a grid change in step 9 is seen by routes in the next tick, and an order is walked in the tick
it is applied in.

## The walking grid (`Grid`)

- Half-tile cells (`CELLS_PER_TILE` 2). Layers: `ground` (what the map says: 0 blocked, 1 open,
  2 steep, 3 ford), `going` (woods and soft ground), `built`, `opened`, `flooded`, `exposed`,
  `bridged`, and what is worked out from them: `cost`, `clear`, `area`.
- `cost`: open ground is `OPEN_COST` 10, a ford twice that, woods and mud by pace (`price`). Every
  price is at least 10, which is what keeps the A* estimate honest.
- `clear`: chessboard distance to the nearest blocked cell, capped at `CLEAR_CAP` 32. A regiment's
  centre may stand wherever `clear >= CLEARANCE` (1).
- `area`: which connected piece of ground a cell is in. Only ever compared, never ordered. Lets a
  hopeless search fail at once. 16 bits, or 32 when there are too many pieces.
- `weight` = `cost` plus a wall penalty that grows the closer the cell is to blocked ground than the
  route's berth wants (`WALL_PENALTY`, at most four times open ground).
- Portal graph in flat arrays (compressed rows): `node_cell`, `pair_first`, `sector_first`,
  `sector_nodes`, `edge_first`, `edge_to`, `edge_cost`. Sectors are 32 by 32 cells. A portal sits on
  the roomiest pair of cells of each stretch of sector edge, one for every 16 cells. Links inside a
  sector are true walking costs at `GRAPH_BERTH` 8.

**One grid a side.** `Nav::grids[0]` is everyone's. From a side's first gate that lets it through
and not others, that side gets its own copy (`Nav::view` maps party to grid). Copies share their
cell runs, but each has a whole portal graph of its own.

## Routes (`Nav`)

State of each regiment slot (`Route`): `Idle`, `Direct` (plain sight, walk at the target),
`Waypoints` (up to 16 stored), `Waiting` (standing, queued), `Rerouting` (walking the old way,
queued), `Failed`.

- `plan` looks at every slot each tick, puts new targets on `queue` (standing) or `later` (walking),
  then serves `queue` first until the budget is spent: 20,000 work units on a 256-tile map, more in
  step with the width, 64,000 from 512 tiles. A unit is one cell checked along a line; a search step
  is four. At least one request is always served. 20,000 units are about 0.4 ms.
- `find`: snap start and goal to open ground, straight line, one-sector A*, else `portals` (A* over
  the graph), then fill in up to 16 portal legs cell by cell, then `smooth`, `spread_through_portals`
  and `tighten`. Longer routes are marked `partial` and searched on while the last leg is walked.
- `lend`: a route just found is lent to friends waiting nearby who go to nearly the same place, so a
  whole army sets off on the next tick.
- `steer` gives the next point, `reached` moves on, `lost` drops the route so the next tick plans
  again, `reroute` queues a search while walking on.
- `slide` and `blocks` are the only gate between a step and blocked ground. Every mover uses them.
- `track` is the brigade's search: at once, not queued, its work charged to the next tick (`owed`).
- Berth (`Regiments::berth`): half the longer side of the block and a cell more, 1 to 16 cells. A
  preference, not a limit.

## Changing the grid (`nav/reblock.rs`)

Entry points: `set_built_all`, `set_flooded_all`, `set_exposed_all`, `set_bridged_all`,
`set_frozen`, `set_going`, `set_door`. All go through `on_every_grid`, which repeats the change on
each side's grid and then shares equal cell runs again. What the grids can tell each other meanwhile
is in `Search::shared`: each sector linked (`linked`, by its ground), so equal sectors are linked once,
and what the change did to the first grid (`First`). A grid whose cells round the change
were the first's takes them from there (`follows`, `follow`) and only makes its own portals and links.

`Grid::change_all` does the work: it puts boxes near each other in groups, and for each group writes
the cells and calls `ground_changed` (clearance in a window 33 cells round the change, by rows; areas,
`renumber_near`, else `renumber_far` which races floods, else the whole map). Then, once for all the
groups, `link_changed`: portals on the edges near by, a search of the sectors that can feel the
change, and their links, written in place where every node kept its number, else into lists made
again with all other links copied (`relink`). Last,
`Nav::reroute_near` sends regiments whose way passes near to search again.

The rule all of it must keep: **a changed grid equals the grid built afresh**, but for area numbers.

## Marching (`step_movement`)

For each slot: skip those on walls; count down falling back; `squeeze` (drop or add files to fit the
ground); a steered hero goes to `step_steered`; locked in melee it only turns; then for a mover:
face about if the way lies behind, wheel (full pace within 45 degrees, half at 90, standing beyond),
square up first in tight ground, take pace from formation, slope, footing and crowd, step aside from
friends, wait behind a friend in tight ground, `nav.slide`, then drift with the current.

Terms worth knowing:

- **Tight ground**: anything blocked within `OPEN_GROUND` (10 tiles). **Cramped**: within
  `ELBOW_ROOM` (5).
- **Patience**: 3 seconds behind a friend that holds its ground, then it goes through.
- **Ghosting** (`Stuck`): kept back for 2 seconds, it marches through friends for 2 seconds.
- **Frontage** is the width ordered; `files` is the width now, after squeezing.

## Crowding (`combat/crowd.rs`)

- `build_grid`: 16-tile cells hashed to 1,024 buckets with an owner split, rebuilt each tick, and a
  finer 4-tile hash of friends.
- `friend_in_the_way`, `room_beside`, `mark_holders`: queueing at narrow places.
- `keep_apart`: a step aside from friends near the way (every 4th tick at most).
- `crowding` (each regiment every 4 ticks) runs, for those at ease, `make_way` (step out of a
  marching friend's lane and back later), `own_place` (a free place near a taken one) and
  `make_room` (step out of a friend standing in it).
- Workers and caravans (`civil`) are left out of all of it.

## Brigades

- Pool of 8 a party, 64 members at most, joined by the brigade number in `MoveTo` or `AttackMove`.
- `step`: drop members with other orders, then for each brigade `march` the anchor along the track
  (no faster than the hindmost can follow), `pack` the rows into the width of the ground, `measure`
  the width ahead, and `steer`: write each member's `target` and pace.
- A brigade only steers by writing targets. If anything else writes a member's target, that member
  has left.
- It lets go (everyone marches alone) when the way doubles back, when rows wider than 24 tiles must
  file, when more than 8 regiments wider than 10 tiles meet a squeezing gap, or when drawn up close
  before one. Doc 42, "What a brigade does not do yet", has the measurements.

## Orders and queues

`Plan` = up to 4 queued steps, the attack-move under way, and whether it has turned aside to fight.
Plans live in a pool of 96 a player (`PLANS_EACH`) to save memory, more than a full army. When a
player has used all of them a Shift order is refused and an attack-move marches as a plain move.

## Sight (`vision.rs`)

- Cover and dark: every regiment, every tick (`spotting`, `spotters` with the near distance).
- Fog of war (Conquest): 32 tiles edge to edge, each regiment and building every `SIGHT_EVERY` 4
  ticks. A sighting lingers 3 seconds. Fog banks halve it.
- Buildings watch as `Post`s, collected and counting-sorted into cells every tick.
- Enemy buildings stay as last seen (`remembered.rs`): one that goes out of a party's sight is kept
  for it till it sees the spot. Show and order by `Structures::known`, `recall` and `missed_on`; plain
  `iter` and `get` tell the truth. `World::sees_building` is sight at this moment.
- Hills and thick woods block it (`lines.rs`): `Terrain::clear_line` from eye to eye, at most 64
  looks along a line, the same both ways. `Vision::behind` marks who has somebody in reach but the
  ground between; with no fog a regiment is looked at every `LINES_EVERY` 8 ticks.
- The traits Scout, Stealthy, Antennae and Tall (`tricks.rs`) scale the spotting distances.
- The game's fog picture is separate: `World::looks` gives where each side looks from,
  `gc_game/src/fog.rs` paints what they see (`Terrain::survey`)
  four times a second. It can differ a little from the simulation at a block's corners.
- `Regiments` never read sight directly. Ask `sees`, `faces` (also heard in the dark) or `hidden`.

## Invariants

1. **Same inputs, same hashes on every machine.** Loops go in slot order, ties break by slot or cell
   index. Searches break ties by heap key, so changing the order of pushes can change a route.
2. **No allocation in a tick**, except in ticks where the ground changes. Search and queue arrays
   are full size from the start; `Search::fit` grows them when the graph grows.
3. **All loops run over the pool's capacity** (1,536 slots by default), not over the live count.
   Always check `alive[i]` first.
4. **What is hashed.** Fields in `regiment_fields!` are hashed for every live slot, so a new field
   there changes every golden. Side tables (`Steering`, stances) are hashed only while in use.
   `Nav::hash_into` hashes routes and queues; the grid itself is not hashed.
5. **Scratch worlds behave like the match.** They share grids but have their own `Search`. That is
   why heap room is stored in the grid (`node_room`).
6. **Work units are play.** The budget decides which tick a route arrives in, so counting work
   differently is a rules change even when every route is the same.
7. `position` never moves onto blocked ground except from blocked ground.

## Versions to bump

- Play changes: `SIM_VERSION` (`gc_sim/src/lib.rs`), bless and pin the goldens. `scripts/rules-bump.py`
  does all of it; `replays/README.md` explains.
- New command or new field in one: codecs in `gc_replay/src/codec.rs` (`FORMAT`) and
  `gc_net/src/wire.rs` (`PROTOCOL`).
- Slower or faster by over 5% in instructions: `tools/gc_bench/baseline.json`, with a reason.

## Where to make common changes

| To change | Go to |
|---|---|
| What ground costs a route | `price` and `going_of` in `nav.rs`; pace itself in `terrain.rs` (keep them in step) |
| How far routes keep from walls | `Regiments::berth_of`, `WALL_COST` |
| Something new that blocks the way | a `Change` in `nav/reblock.rs`, a layer in `layers!`, `cell_cost` |
| When a gate opens | `work_gates`, `GATE_REACH`, `GATE_HOLD` |
| How blocks turn, wait or slow | `step_movement` |
| How friends give room | `keep_apart`, `make_way`, `make_room`, `own_place` in `combat/crowd.rs` |
| Group shapes | `arrange.rs` (no `SIM_VERSION` bump: only the commands sent change) |
| How far an attack-move looks | `HUNT_RADIUS`, `foe_near` |
| Sight ranges | `SIGHT` in `vision.rs`, building sight in the data |

## Gotchas

- `Nav::goal` is where the regiment is going now; for a followed target (a chase) it moves every
  tick. `Nav::found` is the target the route was found for, and `Nav::follow` compares the two to
  decide when to look again.
- `steer` returning `None` means "stand": waiting, idle and failed all look the same to the mover.
- `lost` only marks the slot idle. The new search happens in the next tick's `plan`.
- `Combat::own_place` scans the whole pool, so do not call it per regiment per tick.
- An Auto gate changes every grid except its owner's. A Locked or Open one changes what the owner
  sees too.
- `Brigades` writes `regs.target` every tick. Code that compares targets between ticks to detect a
  new order will be wrong for members.
- Clearing or burning woods goes through `World::change_ground`, never straight to `Nav`.

## Which tests guard what

| Test | Guards |
|---|---|
| `tests/pathfinding.rs` | routes round walls, long routes without stopping, many orders spread over ticks, narrowing through gaps |
| `nav/reblock/tests.rs` | a changed grid equals a fresh one: buildings, doors, frost, burnt woods, areas |
| `tests/gates.rs`, `tests/gatehouses.rs`, `tests/drawn_lines.rs` | who may pass a gate, when it shuts, armies over drawn bridges and through curved walls |
| `tests/brigades.rs` | arriving together, keeping shape, filing through a gap, attack-moves halting for a fight |
| `tests/crowding.rs`, `tests/make_way.rs` | queueing, passing, stepping aside and back, own places |
| `tests/order_queue.rs`, `tests/order_response.rs` | queues and attack-moves; ticks from an order to the first step |
| `tests/arranged_orders.rs` | a scrambled army forms every preset |
| `tests/ambush.rs`, `tests/fog.rs` | hiding, spotting, sight ranges, a chase ending where the quarry was last seen |
| `steer_tests.rs` | the hand-steered hero |
| `tests/determinism.rs`, `gc_replay/tests/goldens.rs` | hashes on every platform and across versions |
| `tests/no_alloc_in_tick.rs`, `tests/no_floats.rs` | no heap in a tick, no floats |
| `tests/fork.rs` | a cloned world plays on exactly like the original; scratch worlds |
| `gc_map/tests/marches.rs` | a report, not a gate: march times over 42 marches (`--ignored --nocapture`) |
| `gc_map/tests/ford_crossing.rs` | ten regiments over a ford, nobody on deep water |
| stress `gated-towns`, `brigade-*`, `rally-point`, `make-way` | real roster and buildings; run with `STRESS=name scripts/pre-pr-check.sh --quick` |
| `gc_bench` `pathing-storm`, `big-storm`, `conquest-6p` | route latency, tick p99, allocations |

No test chases a quarry that keeps moving round an obstacle, and none sends a body that cannot
narrow at a gap smaller than itself.
