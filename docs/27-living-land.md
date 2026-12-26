# 27 · Living Land: organic world generation

*Plan, 2026-10-22. Stage 1, grown land, is built (2026-10-23, see [Stage 1 as built](#stage-1-as-built)), and stage 2, ways through (2026-10-24, see [Stage 2 as built](#stage-2-as-built)); stage 3, Measured maps, and stage 4, sites by reason and habitats, are built too (2026-10-25), and [41](41-finish-living-land.md) finished the rest on 2026-10-30 and 2026-10-31 (Conquest on grown land, Measured as the Field Battle default, riversides and trails). Stage 5, water that runs downhill, is built too (2026-11-22, see [Stage 5](#stage-5-water-that-runs-downhill)). Rivers that wander, uneven banks and a character for every map came on 2026-12-25 (see [Rivers that wander](#rivers-that-wander-and-land-of-its-own-character)), which replaces what the stage 1 and 2 notes say about river lines, banks and ford spacing. The fairness model was decided by Mario on 2026-10-22 (see [Fairness](#fairness)).*

Mario asked for maps that are "truly random, truly chaotic, like nature", where no two things are alike. Today's maps tend to be lines, ovals and circles. This document says why, what replaces it, how maps stay fair, how the biomes get depth, and the order of the work. The concept page with prototype maps is the "Grubcraft Living Land" artifact (https://claude.ai/artifact/S9PTV2MgvKnoHBFZ16s6Wt). The Python prototype that made them is in the project files under `design/world-gen/proto/`.

## Why today's maps look drawn

The Wilds recipe (`crates/gc_map/src/wilds.rs`, see [07 · Field Battle maps](07-world-and-maps.md#field-battle-maps-and-recipes)) describes a map as a list of two shapes:

- **Lines.** Every mountain band, river and thicket belt is a `Shape::Line` stamp through points 8 tiles apart.
- **Discs.** Every copse, meadow, lake, hill and knoll is a `Shape::Disc`, and a biome patch is six discs on top of each other.

Then the loader turns the north half to make the south half (`Symmetry::Rot2`). The rolling ground underneath is noise averaged over that turn. Tuning the stamps can't make this look like nature, so Living Land grows the land from fields of numbers instead.

## How a map grows

Each layer reads the land the layers before it left. All of it is whole-number maths in the game (the prototype uses floats), so every machine builds the same map from the same seed.

1. **Shape.** Fractal noise, bent by more noise (domain warping), gives the broad lowlands and uplands. Inside a wandering "mountain country" outline, ridged multifractal noise draws sharp crests that branch like real ranges.
2. **Rock.** Strata: above a height, the ground climbs in benches. A noise field sets how sharp each bench edge is. Sharp edges are cliffs and soft edges are ramps, so cliff lines follow the land's contours and mountains can be climbed in places. The highest cores become crags, a sudden rock wall along a jagged contour, and the gaps between crags are natural passes.
3. **Weather.** Tens of thousands of simulated raindrops run downhill. They pick up soil on steep ground and drop it where the land flattens, so every slope gets gullies and every foot gets a fan. A light crumbling pass follows.
4. **Water.** A priority flood finds where every drop drains, and flow accumulation says how much water runs through each tile. Where enough gathers there is a river, as wide as its flow. It bends more where the land is flat, and rivers join into networks. Basins that can't drain fill into lakes with their own outlines. Valleys ease down to each river at a width that varies along it.
5. **Biomes.** Wetness (nearness to water plus noise) and height choose meadow, forest, fen, highland or bone waste. Borders are warped contours, never discs. See [Biome depth](#biome-depth) for what grows inside each one.
6. **Settlers.** Sites go where the land gives a reason, and each records its reason: villages on lake shores and river confluences, forts on high ground above a choke, lairs deep in forest or waste far from the starts, standing stones on the highest highland.
7. **Ways through.** There is a route between every pair of starts. Where the land blocks it, the cheapest crossing is cut: a pass at the lowest saddle, a ford at the narrows. In the prototype's test maps the land almost never needed one; passes between crags and shallows on wide rivers were enough.

## Fairness

Mirroring is how every map is fair today, and it is also what makes a map look made. Three ways were prototyped and measured on 512-tile maps. A spread is (most − least) ÷ average across players, so 0% is perfectly equal.

| Option | What it is | Result |
|---|---|---|
| Mirror | Organic land, south half still a turned copy | Twins are exact. The copy shows at map scale, and on six players corner and middle starts already differ (building room spread 34%). |
| Echo | Big shapes mirrored, detail unique | Dropped: put starts on lake shores, grew round lakes, worst spreads (nearest enemy 52%). |
| **Measured** | Unique land; starts placed by search, the Age of Empires II way | 2 players: 0% gap in walk to the nearest enemy on every seed, own resources 3 to 6%. 4 to 6 players: 3 to 16%. |

**Decided (Mario, 2026-10-22): Measured by default, with a lobby option "Fairness: Measured / Mirrored".** How Measured works:

- A search on a coarse grid places the starts so the walk to the nearest enemy (least-cost routes round cliffs, lakes and thicket) is as equal as possible.
- Each player's own resource fields stand the same walk away from their start (the prototype used 30, 55 and 85 tiles), in whatever direction the land allows.
- Every start gets the same flattened clearing, so building room is equal by construction. The prototype only roughed this in, which is why its room spreads on six players are high.
- Team games balance teams, not only players. (built 2026-11-22: allies' walks, see [Team fairness](#team-fairness))
- `gc_mapcheck` reports the numbers and rerolls a map outside the limits. Today it holds Conquest maps to 3% on walking distances. Two-player maps already meet that. Four to six players need the Rust search to do better than the prototype, or per-team limits.

## Biome depth

Mario (2026-10-22): "really maturing and developing the depth and realism of the biomes within the land. Nothing crazy but nice and immersive."

Every patch of ground is decided by the same few things nature uses: **height**, **wetness** (nearness to water, how much drains through, hollows), **which way a slope faces** (sunny south-west sides warmer and drier, shaded sides cooler and mossier), **rock and slope**, and **age** (old growth against young regrowth). Each biome splits into habitats from those. Habitat edges blend over a few tiles, so woods thin out instead of stopping.

| Biome | Habitat | Where it forms | What you see |
|---|---|---|---|
| Meadow | Flower meadow | Sunny, drier flats | Wildflowers, open ground |
| | Grassland | Everywhere else | Grass, the odd veteran oak |
| | Scrub edge | Where meadow meets forest, rough slopes | Bushes and young trees |
| | Wet meadow | Hollows and stream sides | Tussocks, tall grass |
| Forest | Old growth | The heart of a forest | Tall dark trees, mossy boulders, glowcaps; thicket only in the deepest cores |
| | Birch fringe | Forest edges and young stands | Lighter, sparser trees |
| | Fern hollow | Damp dips | Ferns under trees |
| | Glade | Where old trees fell | Open grass, stumps and fallen logs |
| Fen | Sedge tussock | Open wet ground | Sedge and tall grass |
| | Alder carr | Wet woodland | Willows and alders standing in shallows |
| | Peat bog | Hollows | Dark pools and hummocks |
| Highland | Heather moor | Gentle tops | Purple heather, dry grass |
| | Scree | Aprons below cliffs | Fallen rock |
| | Tree line | A band that rises on sunny sides | Wind-bent pines thinning out |
| | Bare rock | Above the tree line, and cliffs | Crags and summits |
| Bone waste | Cracked flat | Flat waste | Crazed pale crust |
| | Bone drift | Lee sides | Wind-combed ripples of bone dust |
| | Rib field | Patches | Bone ribs and spires |
| | Dying grass | Where waste meets green land | Grass giving out |

**Rivers and shores** get the features real ones have: gravel and sand bars on the inside of bends, steep cut banks on the outside, the odd oxbow lake where a loop was cut off, bankside willows and alders in a strip whose width varies, reed beds in slack water, beaches on gently sloping lake shores, and springs and confluences marked as places.

**Worn trails** link villages, forts, stones and starts. Each new trail prefers ground earlier ones wore down, so they merge into a network the way real paths do. They avoid steep ground and cross rivers at shallows.

**Gameplay stays the same rules.** Habitats only choose among what the simulation already knows: open ground, tall grass, woods, thicket, slope and fords. That gives light, readable nudges: wet meadows and reed beds have tall grass to hide in (see [20 · Ambushes](20-ambushes.md)), scree is steep going, glades are open pockets inside forests, and gravel bars are natural fords.

**What it needs from art.** Most habitats are dressed with the existing scenery models ([25](25-scenery-models.md)). The new pieces are:

- a few models: stump, fallen log, alder, sedge tussock and a scree scatter;
- ground materials blended per habitat (grass, flowered grass, forest loam and moss, peat and mud, heather, scree and gravel, sand, bone dust, cracked crust) instead of one tint per land.

`Map.land` is already one byte per tile, so it can carry the habitat.

**Living touches (later polish, render only):** mist pooling on fen and valley floors, fireflies over fens at dusk, butterflies in flower meadows, dust devils in the waste, birds lifting from woods when an army passes, and an ambient sound bed per habitat.

### Clearing land for bases (idea 22)

Mario (2026-10-23): clearing trees and scrub should be part of growing a base. On grown maps the woods are denser and more ragged, so room to build near a start often has to be cut. This is planned and built as its own piece of work, **idea 22** (the mechanics, workers felling and grubbing, animations, stumps and cleared ground), not as a Living Land stage. What Living Land owes it:

- Woods, scrub and thicket stay a **tile cover layer** the game can change at runtime, never baked into the ground mesh or the scenery placement, so a cleared tile can drop back to open ground and the dressing on it can be removed.
- Each tile keeps its **habitat** after clearing, so a felled old-growth tile becomes a glade-like clearing with stumps and loam, and cut scrub becomes rough grass.
- In Measured fairness (stage 3), the **equal clearing** each start gets is the open room before any cutting. If clearing is cheap, `gc_mapcheck` should also count the cuttable woods near each start, so no player starts boxed in by old growth while another has light scrub.

## Stages

Each stage is playable on its own.

1. **Grown land** (`gc_map`). Port shape, rock, weather, water, biomes, habitats and canopy, all in whole-number maths, replacing the Wilds' line and disc stamps. Keep `Rot2` for now, so fairness is unchanged. Plains, Mixed and Wild become dials on the same pipeline: how much mountain country, crag height and forest density. The old Wilds stays as "Classic", so old seeds and replays still load. Target: a 768 map builds in under 3 seconds, measured before merge.
2. **Ways through and walkable mountains.** The pass and ford carver, ramps from soft strata, and shallows on wide rivers. This absorbs "Natural mountains, stage 2" from the [roadmap](13-roadmap.md). Golden replays are re-recorded if shipped maps change.
3. **Measured fairness.** The start search, resource fields at equal walks, equal clearings, team-aware balance, Conquest shares placed by walking distance, fairness limits and reroll in `gc_mapcheck`, the lobby's Fairness option, and the generator version stored with the map choice in replays and the protocol.
4. **Biome look and sites by reason.** Ground materials per habitat, riverside dressing, trails and the few new scenery models. Sites placed by the rules above, with Conquest lairs guarding the rich fields.
5. **Water that runs downhill.** The game had one water line for the whole map, so rivers sat in valleys cut down to it. Highland lakes and falling rivers need a water level per tile, which touches the simulation's ground and the water drawing. Built 2026-11-22: see [Stage 5](#stage-5-water-that-runs-downhill).

## Stage 1 as built

*Built 2026-10-23.* The code is `crates/gc_map/src/grown/`: `field.rs` (fixed-point helpers, value noise, fractal noise, warping, ridged noise, blurs and distances), `shape.rs` (shape and rock), `erode.rs` (weather), `water.rs` and `biome.rs` (biomes, habitats and canopy), with `mod.rs` running them in order. Every value is a whole number (16.16 fixed point), and the crate's float lint covers it.

**How the lobby offers it.** A Field Battle lists **Land: Random**, **Land: Plains**, **Land: Mixed** and **Land: Wild**, the grown maps, and a new lobby starts on Land: Random. The old Wilds are still there as **Classic: Random**, **Classic: Plains**, **Classic: Mixed** and **Classic: Wild**, built exactly as before, so old seeds and replays load. Conquest's big six-player maps are still the Classic Wilds in stage 1 and are named Classic in its list; they move to grown land once fairness is measured (stage 3), because Conquest's shares and lairs are placed by the Wilds' layout. *(2026-10-30: Conquest got grown land as **Land: ...**, mirrored, with its shares placed by walking distance; see [41](41-finish-living-land.md#step-1-as-built).)* The network protocol went from 20 to 21 because the map choices changed.

**How the map is stored.** A grown map's description (`gc_map::grown::describe`) holds the seed, the wildness, the starts, the sites and set pieces; `MapDef.grown` tells the loader to grow the heights, cover, thicket, land and habitat from the seed (cached, so the lobby picture and the battle share one build) and then lay any stamps on top. So a grown map is the same bytes on every machine, and the fingerprints of one map of each wildness are pinned in a test.

**The pipeline, in order.**

1. Shape at half resolution, drawn up to full: broad land, rolling hills and mountain country (ridged crests to the power 1.5), kept off the starts.
2. Strata benches (from 2.7 tiles above the water line, 1.6 tiles high), cliff or ramp by a sharpness field, then crags on the highest cores of mountain country. A "lean" field sets each crag wall's width from 0.35 to 3 tiles of height, so some walls are sheer and some climbable. Heights ease off below the top the map can hold, so peaks don't flatten.
3. Weather: about 70,000 raindrops on a 512 map (scaled by area), run one after another so the result is the same everywhere, then a light crumbling pass.
4. Each start gets a flat clearing, and the mountains keep off a ragged ring round it, not a circle.
5. Symmetry: the land is grown whole, then the south half is made the turned copy of the north along a wandering seam, blended over a band so there is no straight join. The water and biome layers are made symmetric the same way: every noise field the biomes read is blended across the seam, and the water is worked out on symmetric ground, with the map's middle rows as outlets, so rivers that reach the middle end in lobed ponds instead of stopping dead.
6. Water: priority flood and flow, river lines that meander (more on flat land), lakes with a size cap, valleys easing down to the rivers, and shallows across every long river about every 140 tiles of its length (fords).
7. Biomes, the 19 habitats of [Biome depth](#biome-depth) and canopy: woods, tall grass and thicket are chosen per habitat. Thicket stands only deep in old growth, in small knots (never a wall more than 11 tiles long) and never near a start.
8. Ways through ([stage 2](#stage-2-as-built)): a walkable pocket no start can reach (say a mesa ringed by cliffs) gets a ramp, or is broken into rock when small, and a pass is cut where two starts' way round is far longer than the straight line.

**The dials.** Plains, Mixed and Wild set the share of mountain country (11%, 30%, 44%), crest height, how sharp bench edges are, where crags begin and how tall they are, forest density and how much flow makes a river.

**Cover for idea 22.** Woods, tall grass and thicket stay the tile cover layer the sim already reads, written into the `Map` at load, never baked into the ground. Scrub (scrub edge and the like) is its own habitat with lighter cover: tall grass, or woods where the canopy allows, so it can be cleared differently from old growth. Every tile keeps its habitat (`Map.habitat`), ready for a cleared tile to become a glade or rough grass. The ground now reads it ([36](36-habitat-ground.md)); the scenery does not yet.

**Sites and set pieces.** The starts are the seeded map's plateaus. The sites (village, company camp, old fort, lair, standing stones) are placed in the north half on standable ground and turned for the south; placing them by reason came in stage 4 (below). The set pieces are found from the built land: "The heights" and "The far heights" where ground stands well above its surroundings, and "The ford" where enough ford tiles gather. A map with fewer than two gets a knoll at each side.

**Measured (2026-10-23, release build).** A 768 map builds in about 2.1 to 2.4 seconds (`grown_load_time`, run by hand, on a machine busy with other builds), inside the 3-second target. `every_grown_map_passes_the_checker` builds each wildness at 256, 512 and 768 for four seeds (36 maps) and runs them through `gc_mapcheck`'s checks. All pass, and none needed a reroll; the test allows a reroll for one map in five, as the lobby rerolls a map whose starts aren't joined. `cargo run -p gc_mapcheck -- gen Land-Wild 512 SEED OUT.ron` (or `Land-Plains`, `Land-Mixed`) writes a grown map. Screenshots are in the project files under `screenshots/living-land/`.

**Not in stage 1.** Ways through (the pass and ford carver) and the AI's route check are stage 2 (built, below); fairness is still the turned copy until stage 3; grown maps use today's ground colours by land, not the habitat materials, until stage 4 (the habitat ground is built, [36](36-habitat-ground.md); scenery by habitat is: stump, fallen log, alder, sedge tussock and scree scatter are built and placed by habitat, see [25](25-scenery-models.md#habitat-dressing)).

## Stage 2 as built

*Built 2026-10-24.* The code is `crates/gc_map/src/grown/ways.rs`, run as the last step of growing the land, after the biomes. It works on what a regiment can stand on as the game's own nav rules see it (the same half-tile walkable grid, with ground costs), and every change goes to a tile and its turned copy alike, so the map stays its own turned copy.

- **Ramps into cut-off ground.** A piece of standable ground no start can reach (a plateau ringed by cliffs, a valley shut in by crags, in principle a start cut off by a river) gets a ramp from the reachable land at its cheapest crossing (a step costs ten, plus four a tenth of a tile climbed, plus thirty into deep water). The ramp is a straight slope six tiles wide at full height, fading into the land two tiles further out, long enough to climb no more than 0.3 of a tile per tile (under half what the nav rules call steep). It is cut into the high side and built out on the low side, from the land's own height at one end to its height at the other. Where it meets deep water it becomes a ford, 0.2 of a tile under the line. Thicket on it is gone, and bare rock on it becomes scree. Pieces under 40 tiles, where a ramp would be more scar than land, are broken into rock as in stage 1, now with every other tile pushed up or down so no one can stand there.
- **Passes.** Where the walk between two starts (as `gc_mapcheck` walks it, ground costs and all) is more than 1.7 times the straight line, the cheapest way through what is in between is found. A step off standable ground costs three open steps plus the climb, and more into deep water. Each stretch of cliff, river or thicket on that way gets a ramp, or a ford across a river.
- **Rounds.** Ramps and passes run up to four rounds, each checking the land again. Each round cuts a pass only for the worst-stretched pair, since one pass often mends several pairs. Whatever is still cut off at the end is broken, except a start's own ground, which is never broken (and never the reachable land, when a pocket's turned copy is part of it).
- **Narrow mesas and the middle.** On a pocket narrower than the ramp is long, the ramp runs between the two end tiles' own heights, so it climbs onto the mesa instead of cutting a trench across it. Where a ramp meets its own turned copy (near the middle of the map) the stronger hand wins on both sides, so nothing is blended twice.
- **Fords on wide rivers.** A river at least six tiles wide somewhere gets a ford about every 93 tiles of its length instead of 140.
- **Ramps from soft strata** were already in stage 1: a bench edge is a cliff only where the sharpness field says so, and a ramp elsewhere.
- **Floods.** The fords and river ramps are tiles under the water line a regiment can walk, which is what the flooding rivers ([32](32-changing-land.md#fords-that-flood-idea-6)) look for, so a long rain shuts them like any other ford.

**Measured (2026-10-24, release build, 12 maps at 512: four seeds of each wildness).**

- On Mixed and Wild maps, the share of highland an army can reach went from 35–48% to 54–64%. Cut-off plateaus that stage 1 broke into rubble are now high ground with a way up.
- The longest walk between any two starts, against the straight line, went from up to 2.2 times to at most 1.46. The walk to the nearest enemy is unchanged (about 1.0 to 1.1).
- A 768 map still builds in about 2.1 to 2.5 seconds. The loader's height sampling got faster to pay for the extra checks.
- All 36 maps of `every_grown_map_passes_the_checker` pass with no reroll.
- `ways::tests` check that no start or plateau is left cut off and no start pair winds past 1.8 at 256.
- **The computer players' routes.** `gc_match`'s `grown_land_battles_meet` (run by hand) plays two Veteran computer players on a 256 map of each wildness, two seeds each. In all six their armies met within 23 to 77 seconds, and the battle was decided in under four and a half minutes. The minds read the grown land's chokes and ways without changes.

## Stage 3 as built

*Built 2026-10-24, in part.* Measured fairness is in the lobby as four new choices, **Measured: Random, Plains, Mixed and Wild** (`gc_map::MEASURED`). The mirrored grown land stays **Land: ...** and is still the default, because Measured is not yet as even as the doc's limits for four to six players (below). The code is `grown/starts.rs` and the `Fairness` switch on `Grown`.

- **Unique land.** No seam: the land, water and woods grow once over the whole map.
- **Starts by search.** Each start keeps to a window round its plateau, so north, south, corners and middles mean what they always did for handing out starts (`gc_match::battle_starts`). A coarse-grid search moves the starts one at a time to make the walk to the nearest enemy as equal as it can. It scores every way the lobby hands starts out: corners and all six, north against south, everyone for themselves, and column against column. It runs twice. The first pass runs on the land's shape before the water, so the rivers, woods and open ground grow round the chosen starts. The second runs on the finished land as the nav rules see it, a dozen tiles at most, onto dry, standable ground.
- **Equal clearings.** Every start gets the same clearing shape, so its building room is equal by construction.
- **Passes cut sooner.** Stage 2's passes fire at 1.3 times the straight line instead of 1.7, for up to eight rounds, because under Measured the walks are what keeps the starts equal.
- **Paired sites.** Each site in the north (village, camp, fort, lair, stones, knolls, heights, ford) gets a partner of its own in the south, as near the turned spot as the land has room. Nothing is mirrored.
- **Deployment and the lobby preview** read the map's own starts (`gc_match::terrain_view::field_starts`), not the plateaus. PROTOCOL 35.

**Measured (2026-10-24, 12 maps at 512, true walks via `gc_mapcheck`'s search, spread = (most - least) / mean of each start's walk to its nearest enemy).**

- **Two players** are equal by construction: one pair, one walk.
- **Four players (2v2, free-for-all):** 0 to 5% on most seeds, but 10 to 20% on some Mixed and Wild seeds.
- **Six players:** 3v3 2 to 26%. Free-for-all and two-against-two-against-two 3 to 39%. The mirrored land is 1 to 30% on the same measures, since twins are equal but corners and middles are not.
- **The checker:** all 72 maps (36 mirrored, 36 measured) of `every_grown_map_passes_the_checker` pass with no reroll.
- **Build time:** a 768 Measured map builds in about 4.5 seconds (mirrored 2.2), over the 3-second target. The second search and the extra pass rounds are the cost.

**Still to do for stage 3:**

- ~~A finer search, or seeds rerolled against fairness limits, to bring four to six players under about 5%.~~ Done 2026-10-31: a search on the finished land's true walks, and a reroll past 10% ([41](41-finish-living-land.md#step-2-as-built)). Most maps come out under 5%, all under 10%.
- ~~Then make Measured the default.~~ Done 2026-10-31 for Field Battles; Conquest followed on 2026-12-27 ([Conquest land that is never a copy](#conquest-land-that-is-never-a-copy-2026-12-27)).
- ~~Count cuttable woods near starts (idea 22).~~ Done 2026-11-22: every start gets the same open ground within 48 tiles ([Room round each start](#room-round-each-start)).
- ~~Team-aware limits.~~ Done 2026-11-22: allies' walks are scored too ([Team fairness](#team-fairness)).
- ~~Store the generator version with the map choice in replays.~~ Done: `gc_map::MAP_MAKER` in the replay header (format 58).
- ~~Move Conquest big maps onto grown land.~~ Done 2026-10-30 ([41](41-finish-living-land.md#step-1-as-built)).

## Stage 4 as built

*Built 2026-10-24, in part.*

- **Sites by reason** (`grown::describe`). Each site weighs up to twelve places with room and takes the one its kind likes best:
  - a Grubfolk village the most water within ten tiles (a lake shore, where rivers meet);
  - the old fort the ground standing highest over its surroundings;
  - the lair the deepest woods farthest from any start;
  - the standing stones the highest ground.
  - The company camp takes the first place with room.
  - Under Measured, the best place that has a partner in the south wins.
- **Scenery by habitat** and the five new models (stump, fallen log, alder, sedge tussock, scree): see [25 · Scenery models](25-scenery-models.md).
- **Not built:** ~~riverside dressing (gravel bars, reeds, beaches), worn trails~~ (built 2026-10-31, [41 step 3](41-finish-living-land.md#step-3-as-built)), ~~ground materials per habitat~~ (built 2026-10-24, [36](36-habitat-ground.md)), and ~~Conquest lairs guarding rich fields~~ (built with [41 step 1](41-finish-living-land.md#step-1-as-built)).

## Stage 5: water that runs downhill

*Plan, 2026-11-22. Mario's go: "Do number 2, then 3 then 4 then 1" (item 4, Living Land stage 5 with the marsh, forest and desert animals). Built the same day, as this section describes.*

**What was wrong.** The map had one water line. The generator cut every river channel, lake floor and valley down to it, so a river that rose in the hills ran at the bottom of a valley carved to the lowest level of the map, and a basin up on a highland was dug out into a pit at sea level before it could hold a lake. There were no highland lakes, no rivers on a plateau and nothing that fell.

**What changes.** Each tile can have a water level of its own. Water stands on a tile wherever the ground is below that tile's level. Tiles with no level of their own keep the map's line, so the low rivers, lakes, coasts and every Classic map are as they were.

### How the generator sets the levels (`crates/gc_map/src/grown/water.rs`, `levels.rs`)

High water comes in **bodies**, each flat at one level: a highland lake, or a **reach** of a river (16 tiles of its line). Body 0 is the map's line. A river is a chain of reaches, each at or below the one upstream, so where the land falls the river steps down from one reach to the next: a fall.

1. **Rivers follow the land down.** Along each river line the level is taken from the drained land (the priority flood's filled heights, which only fall going downstream): the lowest filled ground under and beside the channel at each point, less a channel a tile deep (`INCISE`), never below the map's line and never rising downstream (a running minimum from the source). A tributary joins at the level of the river it joins. Each reach takes the level at its lower end. A reach less than half a tile (`HIGH`) over the line is at the line: low rivers come out exactly as before, and rivers in the hills stay up in the hills.
2. **Falls and rapids.** Where one reach is lower than the next one up, the water steps down: a fall, drawn as white water. Where the bed drops more than an eighth of a tile a run, the current there is fast (`Flow` speed 3). Nothing is added for them: they come from the land.
3. **Highland lakes.** A basin the flood filled is a lake at its own level: a tile under the height where the basin spills (its brim), and no higher than its highest ground. A lake less than half a tile over the line, or smaller than 300 tiles, stays as it was.
4. **Valleys and banks** ease down to a gentle bank a little above the water's own level, not the map's line, so a high river runs in a shallow valley of its own. The low water's valleys never cut the rims of high water (a guard two tiles round it). Channel beds and lake floors are cut below their own level, fords are raised to just under it (never where the level changes within six tiles, so never at a fall), and the ways (ramps and passes, stage 2) treat each tile's own level as the water.
5. **Kept in its banks.** After the ways have cut their ramps, every body is checked: no dry tile next to its water may lie lower than its level, whether the tile is at the map's line or belongs to another body (a neighbouring lake's or another river's dry bank: built 2026-11-22, `SIM_VERSION` 99, before which only tiles at the line counted, so a lake could stand over another body's lower bank). A river's own lower reaches are not banks: its water falls into them. A body that would spill is lowered to a sixteenth of a tile under its lowest rim, its bed sinks with it, and the reaches below it are lowered to stay at or under it; this repeats until nothing spills (at most 64 rounds; a body still spilling then falls to the line).
6. **The shore.** Dry tiles within six tiles of high water whose ground stands at or over its level, with nothing lower round them but that water, take that level too (the nearest water's). They stay dry; it keeps the water's surface flat out to the bank for drawing. The last tile before the land falls away (or before lower water) keeps the line, so the drawn surface never climbs over lower ground and no dry slope reads as wading. A moved start's clearing never takes a shore's level.
7. **Both halves.** The water is laid out on one half and turned onto the other, as before, so mirrored levels are each other's turned copies. Measured land, Conquest's grown land and the fairness walks read the levels with the heights.

### The simulation

- `Ground::water_levels`: one level per tile (in height units, 0 for the map's line), or empty for none (`Map::levels`). `Terrain` keeps it beside the heights, and every water question reads the tile's own level: in water (`wet`), how deep, fords and shallows (`tile_within`), the floodplain (a highland river's is the shore that shares its level), the ground rain soaks, and anything built over water. A rain flood raises all water by its rise and summer low water drops it, and the rivers' stretches raise their water over each tile's own level, so floods, currents, debris, jams and bridges work on high rivers as on low ones. In winter only the fords and shallows freeze over, as on low water; deep high water stays open.
- The nav grid's deep water and fords come from each tile's own level, so routes, crossings and the computer players' reading of the land follow it with no new rule. A fall is deep water, so it is blocked like the rest of the deep river.
- The layer goes in replays after the flow (`FORMAT` 57); old replays carry none and play on as before. `SIM_VERSION` 95, which players compare in the lobby, covers the new maps; no network message changed shape, so `PROTOCOL` stays. A map without high water carries an empty layer and costs nothing.

### Drawing

The renderer's river texture is now the water's height over the map's line on every tile, in tiles (a 16-bit float, not a byte): the tile's own level (`Terrain::water_levels`) plus any river rise (`set_river_water`). The water, the riverbed, wading soldiers, floating debris and everything standing on water read that one surface, eased between tile centres, as they read the river's rise before (a log riding over a fall slides down it with the water rather than dropping a step at the tile edge; 2026-11-22). Where the water's own level falls steeply with water on both sides (a fall) it is drawn white, with churned streaks that run with the time; the texture keeps the level alone beside the level with the rise (two half floats a tile), so a swollen river's sloping rise never froths. The game's own "ground or water" heights (`Map::water_at`, `Map::surface_at`) replace the map's single line wherever things are stood on water or kept out of it: scenery, villages, carts, walkers, animals, insects, the wall and clearing tools, river debris, mist, the minimap and the ground readout.

### Real use

- **Small armies (a regiment or two, any formation)** on a highland walk round a highland lake as round any lake: its water is deep, its shore open ground. They cross a high river at its fords (shallows just under its own level) or at a bridge, and wade it at 60% pace, open to heavier blows, as on a low river. They cannot cross at a fall: it is deep water.
- **Big armies and lines** reform into a column at a ford or a bridge over a high river exactly as on a low one (the same narrow-passage rule). Brigades and the drill orders see only the nav grid, so nothing changes for them.
- **In combat** a fight at a high ford is a ford fight (slow wading, heavier blows on waders), and high ground still counts from the ground's height, not the water's.
- **Traffic.** Workers and carts in Conquest use the same fords and bridges; a highland river between a base and its fields cuts that walk until a bridge goes up, as a low river does.
- **With floods and weather.** A rain flood raises high water by the same rise, so a high ford can shut in a storm; summer low water opens shallows on high rivers too; winter freezes their fords. Rain soaks the low banks of high water to mud as it does by low water.
- **The computer players** route by the nav grid, so they go round high lakes and use high fords and bridges with no new code; their view of the ground (`gc_ai::Terrain::water`) reads each tile's own level (`with_water_levels`).
- **Stress scenario `high-water`**: six regiments on a plateau cross a highland river four and a half tiles over the line, deep but for one ford. Pass marks: the simulation has the river wet and its banks dry; the routes block the deep reach and make the ford wading ground; the computer players' view has it as water; every regiment arrives, every one wades the ford, and none stands in the deep reach.

### Tests

- Generator (`gc_map`): high water stays in its banks on five grown maps (no dry tile beside water lies under its level), mirrored levels are each other's turned copies, and at least two of them have high water; rivers run downhill (each reach at or under the one above); shore tiles take the level but stay dry; the grown fingerprints are re-pinned.
- Map and simulation agree (`gc_map`): on the grown Field Battle maps, a tile the simulation has under its own level is wading or deep water on the routes, and one over it is not.
- Simulation (`gc_sim/tests/high_water.rs`): a highland lake is wet at its own level and dry without it; wading it is slow; rain soaks its bank; it plays the same every run. Every Classic map and every map without high water plays bit for bit as before.
- Replays: the level layer round-trips, and levels that don't fit the map don't read.
- Renderer: the half floats match the standard; a map without high water uploads nothing more.
- Map check sweeps (`gc_mapcheck`, a quarter of the grown and lobby maps per PR, all of them in the batch) keep every start joined and Measured fair.

## Rivers that wander, and land of its own character

*Built 2026-12-25.* Mario: "make the terrain generation truly dynamic. For example you can see the rivers are still very linear", and "in general the terrain should have a truly dynamic and natural spirit". Every grown map changes: the Land maps and the Measured ones in Field Battles, Conquest's grown land, and the launch maps grown from a preset. Classic maps and the hand-written siege maps are as they were.

### What made it look drawn

- A river followed the way a raindrop takes, which is nearly the shortest way to the edge, then got a little wiggle of its own. Real rivers spend thousands of years moving sideways. Ours never did.
- Rivers were one line from source to mouth, one width all along, with the same bank on both sides.
- Hills were the same size on every map, and lay in no direction. The dials were three fixed sets, so two Mixed maps were two pictures of the same country.

### The river's course (`grown/course.rs`)

1. **The drainage** still says which way the water goes, so rivers run downhill, join and reach the edge or a lake.
2. **Swing.** The course is swung off that line by broad and small noise (26 and 11 tiles), a little at a time, going round what it may not cross.
3. **Wander.** Then the bends grow for 72 rounds. A bank is eaten as fast as the bend there, and the bends just above it, are tight (Howard and Knutson's model). So bends grow, lean down the valley and double back. A loop that closes on itself is cut off, and on low ground a long one can stay as a crescent lake (one a river at most).
4. **Room.** The land says how freely each point may move: far on a flat plain, hardly at all in a gorge, never into a start's clearing, not across its own turned copy on mirrored land, and less and less near the map's edge. A river that comes within 8 tiles of the edge runs off the map there and doesn't follow the edge.
5. **Forks.** A wide river on flat land parts round islands and comes together again.
6. **Width** follows the water that has gathered by that point and varies along the way, so a brook at the source is a broad river at the mouth.

### How much water

Mario, on the first pictures: "lets make sure not to overdo it too much with water features but don't think I don't love it!" So the seed also draws how wet the land is (`Dials::varied`):

| Land | How often | Water |
|---|---|---|
| Dry | one map in six | none, or one or two short rivers (0 to 1% of the map) |
| Usual | four in six | a few rivers (about 2 to 6%), islands seldom, lakes small if any |
| Wet | one in six | more rivers and forks, and some lakes (about 6 to 8%) |

Marrowfen stays a fen, and Hollow Lung has a few rivers round its bowl. A river that joins another or leaves the map within 36 tiles of its source isn't laid.

### Banks

The ground rises from the water at a rate that changes along the shore: a long low meadow here, a hollow behind it, a dry rise there. So when a river floods, the water's edge runs in and out over the low ground and not in a straight line along the tiles.

### The lie of the land (`Nature` in `grown/shape.rs`)

Each seed draws a character for its map before any land is grown: which way the ranges run and how stretched they are, how wide and high the hills are, whether the land lies round a great vale or has a spine of high ground across it, and how far it falls from one side to the other. The dials of Plains, Mixed and Wild are then moved a good way by the seed (`Dials::varied`: mountains, crest height, sharp or soft benches, how many rivers, how large the lakes, how much forest, how much the rivers bend and part). A launch map made from a preset keeps its own dials and a steadier lie: its rivers differ, and its hills a little. Hollow Lung's bowl is bent out of round, but for its four corners, where the Shrines stand on the rim. Woods thin out toward their edges and toward the starts, and no longer follow a river as a band of even width.

### What keeps it playable

- **Fords** come about every 80 tiles on rivers of 28 tiles or more (about every 53 on wide ones; none where the water falls), since a winding river is longer and closes off more ground.
- **Ways through** run up to eight rounds, and the start walks settle together with them, up to three times. Whatever a loop of river cuts off gets a ford or a ramp, or grows over with thicket if it is tiny.
- **Dry bars in a river** (left between two reaches of one water) are drowned, so they never read as a crossing.
- **Measured** land whose walks come out more than 10% apart is grown again from another seed, twice at most.
- `MAP_MAKER` is 2, so a replay recorded on the old land is drawn on the ground it stored. `PROTOCOL` moves too: two builds that grow different land can't play together.

### Glades (`open_glades` in `stamp.rs`)

No wood, thicket or scrub stands within 5 tiles of a creep camp or the Heart, 4 of a Shrine or 3 of a Bloodseep place or frontier site, on every map (`Kind::glade`). What is drawn there and what the rules hold are the same, so nobody is slowed, hidden or blocked by trees that can't be seen. Tall grass stays, and still hides. Woods keep standing round seeps and veins, where the drawing has them too.

### Real use

- **Small armies.** A regiment crosses at any ford. With one about every 80 tiles there are usually two or three in reach, on different bends, so an enemy holding one ford can be walked round.
- **Big armies and lines** reform into a column at a ford, as before. The inside of a bend is a pocket with water on three sides: strong to hold (one way in by land), and a trap for an army pushed into it.
- **In combat** a loop lets archers on the near bank shoot across the neck at both reaches. Wading keeps its rules (60% pace, heavier blows).
- **Bases and traffic.** No river runs through a start's clearing, and the room to build round each start stays within 4% of the middle one. Workers and carts take fords and bridges as before.
- **Bridges and dams.** Both are drawn bank to bank, and a dam is straight and square to the flow, so on a tight bend the ghost is refused and the player moves a few tiles to a straighter reach. The low river below a dam opens new crossings on about half its stretches (tested between 15% and 70%), so a dam is worth building and doesn't empty the river.
- **Floods.** Low meadows flood first and dry rises last, so the way round a flood depends on where you stand.
- **Sieges** on grown land lay their fortress by the same room rules.
- **Computer players** read fords, routes and chokes from the walking grid, and need no new rule.
- **Stress scenario `winding-river`:** eight regiments cross a river that doubles back, on grown land. All must arrive, dry-shod or wading, and none may stand in deep water.

## Finishing touches (2026-11-22)

Three items left open in stage 3 and its fairness notes were built on the same day. Each changes Measured Field Battle maps, and the first also changes the grown land of Conquest and the mirrored Land maps. Nothing else in the lobby changes.

### Room round each start

**What it does.** Every start already had the same flattened clearing, but the land past it differed. Within 48 tiles of a start (48 on a 512 map, scaled to the map), one start could have 55% less open ground than another on Measured land, and 35% less on a Conquest map, corner against corner. Now the last step of growing land counts the open standable ground within 48 tiles of each start in play. Open means standable: not woods, scrub or thicket.

- A start below the middle gets its nearest woods and scrub cleared, in a ragged order. Felled woods become Glade and cut scrub becomes Grassland.
- A start above the middle gets scrub (ScrubEdge, tall grass) grown on meadow at the far edge of its open ground, never within 24 tiles of the start.
- Each start is brought within 4% of the middle. The middle is held to what every start can reach.
- Thicket, cliffs and water are never changed. Thicket is a wall that the walks count.
- On mirrored land every change is made to a tile and its turned copy.
- Conquest maps under 512 tiles count only the four corners.

**The numbers.** Seeds 1 to 3 of each wildness, at 512 Measured and at 448 and 640 Conquest: the open room is within 0.3 to 9.2% of each other. Before, it was up to 55% apart.

**Test:** `room::tests::every_start_has_the_same_room_to_build`.

**Real use.** A Conquest base and its expansion grow into equal open ground. No player spends minutes felling old woods while another builds at once. Scrub grown on the rich start is quick to clear (3 seconds a tile, against 8 for woods). Woods cleared near a poor start take away some of its hiding places.

### Team fairness

**What it does.** The Measured start search now scores teams as well as players. For each way the lobby hands starts out to teams of the same size (two against two on the corners, three against three, and two against two against two in columns), it takes the longest walk between two allies on each team. That walk counts at half weight. Allies' walks may be up to 20% apart before they count as much as the 10% gap for enemies. So help is about as far away on every team.

**The numbers.** On 512 Measured maps, every handout stays 0.2 to 8% unequal (4 seeds of each wildness).

### Three and five players

**What it does.** Before, three or five players used the six slots with gaps. Three stood on the corners with one empty, so someone was squeezed between two neighbours. Five stood on six slots. Now a Measured Field Battle map made for three or five players puts that many starts evenly round a ring around the middle. The ring's radius is as far out as the six slots' rows: half the map's side, less the inset (a sixth of the side from 512 tiles, a quarter under). The seed turns the ring, and the first start is the furthest south.

The lobby's picture shows the ring as orange dots, and the map changes when a player joins or leaves. Allies sit side by side round the ring: you take the southern start, your allies the next ones round, then each other team in turn. The search scores everyone for themselves on a ring. Two teams on a ring are neighbours, so the middle player of a team of three is further from the enemy than its ends. That is the shape of a ring, not unfairness.

Land (mirrored), Classic and Random maps, and Conquest keep the six slots. A turned copy cannot hold three or five players fairly, and a Conquest map keeps its four or six starts however many play.

**The numbers.** Measured, 3 or 4 seeds of each wildness: three players at 640 tiles are 0 to 4% unequal in walks to the nearest enemy, and five players at 768 tiles are 0 to 5% unequal. A map builds in about 2 to 4.5 seconds. `gc_mapcheck gen Measured-Wild:3 640 SEED OUT.ron` writes one.

**Protocol.** `PROTOCOL` 49. The same map choice now makes different land, so the two builds must not play together.

**Real use.** In a three-way free-for-all no one is caught between two neighbours: each start has both foes at the same walk. In a five-way game every start has two neighbours at the same walk and two further off. Armies leave each base toward either neighbour, so no base is the only way through. In two against three, the team of three's middle player is shielded by its allies. Computer players need no change, because they read starts and routes from the map. `gc_match`'s `ring_battles_meet` (run by hand) plays Veterans only, three for themselves on 256 tiles and two against three on 320, two seeds each: the armies met 47 to 130 seconds in, and each battle was decided in 4:36 to 6:00.

**Tests:** `starts::tests::a_ring_stands_evenly_round_the_middle`, `rings_of_starts_are_within_the_limit` (three and five at every wildness), `battle::tests::a_ring_seats_allies_side_by_side`, `rings_are_for_three_or_five_on_measured_land`, and pinned ring fingerprints. `--battle veteran --players 3` starts a three-way free-for-all against the computer.

## Conquest land that is never a copy (2026-12-27)

Mario (27 Dec 2026): the random maps disrespected the spirit he had asked for. Conquest was the last place that still grew half a map and turned it round, so every river, hill and hamlet came twice, and every base had the same things in the same places round it. The code is `crates/gc_map/src/grown/share.rs`, with the start search in `starts.rs`.

**What it does.** Every grown Conquest map (**Land: Random, Plains, Mixed, Wild**, **Hollow Lung** and **Marrowfen**) is now grown whole, as Measured Field Battle maps are. Nothing on it is turned round for anyone: not the land, not the resources, not the camps and hamlets, not the Shrines on Hollow Lung's rim. Resource amounts, how many sites a map has, prices and unit stats are as they were. The Classic maps and Field Battles' Land maps are still mirrored, and say so.

**How it stays fair.**

- **Same things, same walk, different places.** Every start gets the same list of things (`Preset::share`) and walks as far to each as every other start, within 3%. Which way each lies is the land's to say.
- **Placed for a reason.** Of up to 24 places at the right walk, drawn at random, a piece takes the one its kind likes best: seeps in soft low ground, veins by rock, hamlets by water, Shrines on high ground, Bloodseeps in the waste, the frontier on the way to the Heart. Places liked alike are drawn, so no map leans one way.
- **Maps differ in reach.** Each thing outside a base stands 90 to 120% of its old distance out, the same for every start on a map but not from map to map.
- **Nobody else's.** A start's own things are at least a quarter nearer to it than to anyone else, and the fields fought over are on the Heart's side of home.
- **The wild.** Villages, the town, forts, lairs, camps, standing stones and the Bazaar go where their kind has a reason to be. Of the better half of those places the one is taken that leaves starts that stand alike the most equally near to the wild so far (within 12%). No hamlet, Shrine or lair's field is nearer to anyone than their own.
- **Starts and the Heart.** The search settles every start on the finished land's true walks, and counts the walk to the Heart too. The Heart stands within 12 tiles (scaled) of the middle. Starts that stand alike (the four corners, and on six the middle two) are within 10% on the walk to the Heart and to their nearest enemy.
- **Checked again as shipped**, as before: the finished map is walked again, and a seed that fails grows other land, up to 16 times, then the Classic map. The Grub and Marrow each start can gather by minutes 5, 10 and 15 must agree within 3%.

**`gc_mapcheck`** knows such land (`unmirrored_conquest`): it holds the Heart and the nearest enemy (and the Shrines, where Large Hollow Lung has four for six starts) to 10% between alike starts and everything else to 3% between all of them.

**The numbers.** 76 maps (every wildness and both launch maps, 320, 448 and 640 tiles) all grew and passed the checker; the wildnesses nearly always on their first land, the launch maps often on their second or third. A map builds in about 1 to 2 seconds at 448 tiles and 3 to 5 at 640, three at once on a four-core machine. `MAP_MAKER` 3 and `PROTOCOL` 76: the same map code now makes other Conquest land, so two builds must not play together. Replays keep the ground they were played on; an unfinished match from an older build can't be carried on, as after any change to how land grows.

**Real use.**

- **Armies.** Formations have about the room they had: the widest that can march between all starts and the Heart is under nine tiles on about one map in seven, on the old land and the new. Launch maps still turn down land that would not let nine tiles through. Since the sides differ, the short way out of one base is not the short way out of the next: scouting tells you something it could not before.
- **Ways round.** Every start has a second way to its nearest enemy, at most 2.2 times as long as the first, so no base can be shut in by one wall or gate.
- **Water.** Rivers cross a map once and go where the land falls. One side may have the river at its door, with a bridge to hold and a dam to build, and the other a dry front with a ridge.
- **Building.** Each start keeps its flat clearing and the same open ground round it as on Measured maps.
- **Computer players** read starts, fields, routes and rivers from the map and never relied on the copy. Their Conquest matches, river works and dams run on the new land (`ai_only_*`, `river_ai`).
- **Handouts.** Two players start across the map from each other, as before.
- **The first Tremor.** Its Bloodseep is the site furthest from all the starts. On a copied map the four corners tied and the seed drew one; now it is the outermost, with two players often an empty corner's. So the computer players work a Bloodseep in fewer matches (4 of 24 by minute 13, 14 of 24 before), though they still choose the ones within reach and gather as much Grub in all (16,300 a match on both).

**Tests:** `share::tests` (no side is a copy; which starts are alike), `every_grown_conquest_map_passes_the_checker`, `every_launch_map_passes_the_checker`, the stress scenario `launch_maps`.

## Costs and risks

- **Load time.** The Python prototype takes 20 to 40 seconds a map. The game runs erosion, drainage and the start search on coarse grids. Estimated 1 to 3 seconds for a 768 map; measured in stage 1 at about 2 seconds.
- **Same map everywhere.** Online play needs identical maps on every machine. Erosion and river tracing are the new parts to pin with hash tests, the way `Map::generate` is pinned today.
- **The computer players.** The battle and Conquest minds read chokes and routes from the map, and organic maps have more varied chokes. Their route reading gets a check in stage 2.
- **Replays and seeds.** Maps are rebuilt from their seed, so the map maker's version is saved with the map choice: `gc_map::MAP_MAKER`, bumped whenever the same choice, size and seed make different land, and stamped in each replay's header (replay format 58). A replay whose stored ground isn't what this build makes from its choice is drawn from the ground it stored, `Map::from_ground`, so the soldiers walk on the ground you see; that ground has no land colours, and the viewer says so, naming an older map maker when the stamp (or no stamp, before format 58) says that is why. A replay from another map maker whose land came out the same is drawn as usual. Old replays keep playing on Classic.
