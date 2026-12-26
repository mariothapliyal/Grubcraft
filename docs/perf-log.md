# Performance log

Before and after numbers from each milestone's performance pass ([12 · Performance](12-performance.md#the-loop)). Newest first.

## Tried and left out: noise from a table, and older changes to pairing and the computer players (2026-12-27)

**The ground's noise from a table.** The ground works out some two dozen noises a pixel. Drawn once into a table of 4096 x 4096 floats (64 MB) and read four corners at a time, the same picture on GitHub's Mac took 0.03 to 0.28 ms less of a 13 to 15 ms frame on Ultra, and 0.9 ms less of 8.8 on High. A first trial, with every noise read from a table and the values wrong, had promised 1.5. On lavapipe 457 of 35 million pixels came out different, up to 8 of 255. Too little for 64 MB more. Half floats put 2% of the pixels a step out, and a choice in the shader between the table and the sums costs more than the table saves. The branch is `claude/project-thread-59po8j-noise`, PR 569.

**The picture's last steps** (the composite, the glow, the sky, the reads of past frames): each left out by itself on GitHub's Mac, none was worth a tenth of a millisecond.

**A grid for pairing soldiers in melee** (PR 518): exact, but slower than the scan whenever everybody picks a new foe (120 regiments, 97 to 128 µs), and 30 µs quicker when nobody does. All the CPU's work on the soldiers' picture is 0.4 to 0.7 ms a frame in the grand battle (`presentation_bench`), so there is little there to save.

**Shared workers for the Warlord's rehearsals** (PR 516): it says setting out a round takes 5 to 9 ms. On main it takes 0.2 ms, 0.4 at most (64 rounds in two Warlord battles). **Quicker searches for a town's ring of walls and for thicket** (PR 517): the minds' longest tick is about 10 ms of the 50 a tick has, on its own thread, so nobody would see it.

**What is left of the memory.** 600 frames into `four_teeth` with four factions (Ultra, cloud build container) the graphics memory is 1.9 GB: 998 MB of maps and 423 MB of meshes for 206 families of models, 94 MB of plants' maps, 64 of the noise table that was left out, and nothing else over 45. The heap is 125 MB. Looked at and left:

- Of 259 materials 27 have a glow and metal layer of a single colour, 17 MB in all. Over all of them only 15% of that layer's blocks are different ones, but to store each once every read would have to look up where it is, and the GPU's time is what a frame is short of.
- 206 families are more than are in sight: a side near the camera may put down any building of its tier at a stroke, and a frame that has to read one waits for it (87 ms in this run). Reading fewer ahead would trade memory for hitches.

## A river in flood without a hitch (2026-12-26)

**Why:** the longest ticks of a match in the living world are the ones in which a river floods or thaws. Some 700 boxes of ground change in ten groups, and each side's grid worked out the clearance, the areas, the portals and the links again after every group.

**Change, with the same grid to the last number:**

- The portals and links are made once, after the last group.
- Clearance and areas round a change are worked out by rows and by runs of cells, not cell by cell.
- Only the sectors whose cost, or clearance as far as a link looks at it, came out different are searched again, and where every portal kept its number the links are written in place.
- A side's grid that stands as the first one does takes its cells from it.

`match_speed`, 20 minutes, `MATCH_LIVING=1`, cloud build container, the simulation's three longest ticks, ms:

| Players | Before | After |
|---|---|---|
| 2 | 48.7, 55.1, 47.5 | 20.0, 23.0, 20.6 |
| 6 | longest 136 | 20.5, 23.3, 34.2 |

With six players the 99th percentile of a simulation tick fell from 1.68 to 1.15 ms. A test plays changes on a grid that follows another and on one that works them out alone, and compares every number.

## Tried and left out: the ground worked out once a pixel (2026-12-26)

**Idea:** the ground is about half of every frame, and a pixel on a triangle's edge pays for it more than once. So draw only its depth and place first, then work out the material once for each pixel.

**Why not:** on lavapipe it saved 28% of a frame. On an M4 (`four_teeth`, Ultra, 2560x1520, three pairs of runs in turns) the GPU took 12.98, 13.46 and 13.66 ms the old way and 13.13, 12.51 and 13.08 the new: 4% at best, within what two runs of one build differ by. Apple's GPUs already skip what will be covered. Nor is it the same picture to the last bit: up to 91 of 3.9 million pixels came out more than 5 of 255 apart, along cliff edges.

**Learnt:** look for savings in the ground with timings from a Mac, not from lavapipe. In that pass's fragment shader `pack2x16snorm` came out as 0 on GitHub's Mac, where packing by hand did not. The branch is `claude/project-thread-59po8j`.

## Only the art a match shows, and a quicker launch (2026-12-26)

Every match held the art of all four factions, 2.2 GB on the GPU, unpacked twice at launch. The picture is the same as before: `four_teeth` on Ultra differs from the old build in as many pixels as two runs of the old build do from each other (0 or 1), but for the last row of the second table.

M4 at 2560x1520, `four_teeth`, four players, seed 7, Ultra, 600 frames, `--no-governor --gpu-times`; before is 0.2.0, after is commit b2bd0e38 (three runs, the governor's timer already mended in it):

| | Before | After |
|---|---|---|
| First picture after the start | 5.0 s | 2.0 s |
| Memory at the first picture | 3,045 MB | 842 to 860 MB |
| Memory at the end | 3,422 MB | 2,467 to 2,503 MB |
| Most memory at any time | 3,649 MB | 2,506 to 2,547 MB |
| A frame, mean | 17.1 ms | 15.0, 15.1, 15.9 ms |

What did it:

| Change | What it saves |
|---|---|
| Each family of models is read when a match first has a use for it, by two threads, asked for ahead of when it is drawn (`gc_game/src/art_ahead.rs`) | about 1 GB, and most of the launch |
| The first map is made and the art read while the renderer is made | the rest of the launch |
| Art goes to the GPU 4 MB a frame | the worst frame, 27 ms with families copied whole, is 16 to 17 |
| Each family has a buffer of its own. One buffer for all was made anew nine times in a match, up to 456 MB beside the 363 before it, and the frame waited for the GPU to clear it | frames of 42 and 48 ms, and 170 to 480 MB at the peak |
| wgpu's counters are left out of the loops in the game's shaders, which all end (`shader.rs`) | about 1 ms of a frame on Ultra |
| Where fog, marks and habitat are the same for tiles around, the ground leaves out the noise that moves their edges (`calm.rs`) | a little of the ground, and 78 pixels of a frame differ by 1 step of 255 |

**Tried and dropped:** unpacking only the parts of the art files a launch needs. It took 4.2 s here against 3.7 for whole files: the tables lie spread over the files, so three quarters of each had to be unpacked all the same. It is worth another try only if the packs are baked with their maps last.

## The GPU's time on a Mac (2026-12-26)

The game added up its passes' times to know how long the GPU takes for a frame. Apple's GPUs begin a pass long before the one ahead of it is done, so on an M4 the sum came to about three times the frame, and what goes by it (the governor on High and Ultra, the automatic resolution on Balanced and Battery) eased looks off a machine with time to spare. 0.2.0 does this. A frame's time is now the time any of its passes was at work (`busy` in `gc_render/src/timing.rs`), and the log says when the governor eases looks off or brings them back.

Played as a player does, at the 60 frame limit, on an M4 at 2560x1520 (`four_teeth`, four players, seed 7, 900 frames):

| Setting | GPU ms a frame, as read before | What it did | Read now | What it does now |
|---|---|---|---|---|
| Ultra | 34 | 6 looks off by frame 600, 9 by frame 890 | 12.8 to 13.5 | nothing off |
| Balanced | over its budget | drew the world at 75% | 7.7 | 100% |

The frames were 16.7 to 16.8 ms long in every run, before and after. Of the picture, 0.6% differs clearly, mostly thin and soft shadows.

## What stands still (2026-12-23)

The settled dead and the buildings at rest are posed once and drawn instanced from kept meshes (`gc_render/src/still.rs`; [the renderer's map](codebase/render.md#what-stands-still)). Measured with a temporary headless harness on a flat part of one map, camera still at 110 tiles, 1280x760, Balanced, 4x MSAA, lavapipe in a cloud container with other builds running; "off" is `set_still_cache(0)`, the skinned path. The counts hold on any card. The times are 12 frames (a) or 5 frames (b, c).

| | (a) 150 building pieces | (b) 150 pieces, 900 dead, 100 living | (c) 10 dead, 300 living |
|---|---|---|---|
| Vertices posed, off / kept | 66,013 / 0 | 2,783,754 / 268,691 | 840,136 / 816,350 |
| Vertices drawn (both) | 66,013 | 2,783,754 | 840,136 |
| Instance and job bytes, off / kept | 10,984 / 9,600 | 79,368 / 74,808 | 21,480 / 21,248 |
| Meshes kept, bytes | 24, 249 KB | 41, 1.24 MB | 9, 526 KB |
| `skin`, ms, off / kept | 2.5 / 0 | 77 / 11 | 24 / 30 |
| `shadow`, ms, off / kept | 6.3 / 0.6 | 244 / 28 | 89 / 78 |
| `world`, ms, off / kept | 599 / 602 | 11,600 / 12,151 | 3,742 / 3,896 |
| GPU ms a frame, off / kept | 629 / 623 | 11,949 / 12,216 | 3,882 / 4,031 |

Posing and the sun's map drop with the share of figures that stand still. The world pass draws the same vertices; those times were taken with the ground looked up for every kept vertex, which is now done once a figure.

The dead alone, with that and one vertex budget for kept and skinned figures (`still_bench` in `gc_game/src/still_pictures.rs`: camera at 110 tiles, 480x270 so that the vertices show, Balanced, 4x MSAA, lavapipe, the two in turns, the quickest of three):

| | 900 dead | 3,000 dead | 30,000 dead |
|---|---|---|---|
| Vertices posed, skinned / kept | 1,668,600 / 0 | 4,194,048 / 0 | 4,193,750 / 0 |
| Vertices drawn (both) | 1,668,600 | 4,194,048 | 4,193,750 |
| Triangles in the world pass (both) | 921,000 | 2,252,000 | 2,273,000 |
| Left out by the budget (both) | 0 | 413 | 27,394 |
| `skin`, ms, skinned / kept | 60 / 0.2 | 146 / 0.2 | 137 / 0.7 |
| `shadow`, ms, skinned / kept | 112 / 94 | 294 / 204 | 264 / 225 |
| `world`, ms, skinned / kept | 822 / 746 | 1,768 / 1,544 | 2,011 / 1,828 |
| GPU ms a frame, skinned / kept | 1,000 / 846 | 2,215 / 1,754 | 2,418 / 2,059 |

Planning them on the processor (`planning_bench` in `gc_render/src/still_plan.rs`): 0.02, 0.04 and 0.44 ms; with a look up, a sort and a copy a figure it took 4.3 ms for 30,000.

## Computer players' thinking (2026-12-22)

Every General looked for a bridge on its first think, all on the same tick, whether or not water cut it off, trying up to 1,287 shapes of deck and flood-filling the far bank for each. Now it looks only when cut off and spreads the look over its thinks; which ground joins which is worked out once and kept until the ground changes; mud and rubble are followed tile by tile as they come and go instead of the whole ground read again (5 ms each time on a Large map); the thicket search prices only the tiles it reaches; and each player's planners start at a place of their own in the round. No change to the simulation: every golden replay verifies unchanged. A drawn band (`Curve::band`: bridges, dams, ramps, and the player's own bridge tool) now looks only at the tiles and the stretches of curve near each other, with the same answer, which made asking whether a bridge fits about four times cheaper (200 to 55 us).

Six General AIs, 20 minutes, Large Wilds (`match_speed`), cloud container:

| | Before | After |
|---|---|---|
| Minds' worst tick | 623 ms | 9.8 ms |
| Minds' p99 | 0.80 ms | 0.50 ms |
| Minds' ticks over 16.7 ms | 12 | 0 |
| The same in the living world: worst, ticks over 16.7 ms | not measured | 9.6 ms, 0 |
| Two Generals cut off by a river: worst | not measured | 4.8 ms |

They still bridge: with a river between two Generals, both built their bridge in 12 matches of 12 (seeds 1 to 12; 10 of 12 before).

## The kept ground (2026-11-27)

What the ground is at each pixel (palette, grass and soil detail, habitats, rock, marks, lands, snow) is stored the frame after the camera, the land and the weather settle, and read back on the frames after; only its lighting, the water and the fog of war are worked out again. Six-player General battle, seed 3, lavapipe, 1280x760, three runs each against main at #435 (40 frames averaged; 100 for the runs 200 s in).

| | main | this change |
|---|---|---|
| Still camera (battle start), anti-aliasing on, GPU ms a frame | 943.7, 977.3, 978.1, 960.9 (mean 965.0) | 801.8, 791.2, 818.4 (mean 803.8, −16.7%) |
| Still camera (battle start), anti-aliasing off | 375.0, 382.7, 381.7, 378.7 (mean 379.5) | 286.3, 283.3, 283.3 (mean 284.3, −25.1%) |
| Still camera 200 s in (`GC_HOLD_CAMERA=1`), regiments marching, anti-aliasing off; main's picture drawn by `--no-kept-ground` | 382.4, 383.6, 376.1 (mean 380.7) | 281.7, 286.5 (mean 284.1, −25.4%) |
| Moving camera (200 s in), anti-aliasing off, 100 frames, first version | 565.4, 570.6, 609.1, 606.3 (mean 587.8) | 592.8, 595.2, 611.9, 615.4 (mean 603.8); with `--no-kept-ground` 581.2, 610.1, 594.4, 592.4 (594.5) |
| Moving camera, anti-aliasing on, 100 frames, first version | 1859, 1924, 1846 | 1975, 1970, 1864 |

This container is about twice as slow as the one that measured #435, so compare within a table only. Still frames differ from main on 0.6% of pixels with anti-aliasing (at most 5 steps of 255, on the edges between the ground's triangles) and 0.1% without (at most 3); with `--no-kept-ground` the picture is main's, pixel for pixel. A first version stored the colour and normal as half floats in three images: 6% of pixels moved, and a review found that its three images could each end up holding a different fragment's ground at a pixel on a real GPU (lavapipe shades in order, so it never showed); both images now carry the ground's distance, and the colour is stored exactly. Before marks and lands out of view were ignored, a still camera mid-battle would have stored the ground again four times a second; changes are now tracked by chunk. Storing the drawn height instead of working it out again took the still frames from 858 to 804 ms (anti-aliasing on) and 298 to 284 (off). The moving camera runs the same shader and draws as main; its 1 to 3% is inside the run-to-run spread but was the same way round in every set. 31 MB more GPU memory at 1280x760. No change to the simulation.

## Shadows kept, and off-screen casters (2026-11-27)

The sun's view of the ground and of the scenery that does not sway is kept between frames and drawn again only when the sun's view, the ground, its chunks or that scenery change; trees, soldiers and boxes are drawn over a copy each frame. Scenery outside the view that only casts onto it is left out of the world pass and drawn into the shadow map at its coarsest level. Six-player General battle, seed 3, lavapipe at 1280x760 without MSAA, cloud container, 40 frames averaged, three runs each against main.

| | main | this change |
|---|---|---|
| Still camera (the battle's first seconds), GPU ms a frame | 481.5, 455.8, 464.1 (mean 467.1) | 394.3, 389.4, 388.9 (mean 390.9, −16.3%) |
| the sun's pass alone | 105.1 | 46.5 (−56%) |
| Moving camera (200 s in, the director camera), GPU ms a frame | 533.8, 528.9, 527.1 (mean 529.9) | 519.7, 514.0, 515.1 (mean 516.3, −2.6%) |
| Still camera at dusk / golden hour (one run each) | 459 / 471 | 381 / 387 |
| Scenery triangles in the world pass, still camera | 642k | 259k |

The still-camera frames are identical to main pixel for pixel at noon, golden hour and dusk. The copy of the kept map (8 MB) is not in these totals (it is not inside a pass); 8 MB more GPU memory. No change to the simulation.

## GPU work for integrated graphics (2026-11-26)

The GPU's time for each pass is now measured (`--gpu-times`, the dev overlay; see [12](12-performance.md#gpu-work)). Six-player General battle, seed 3, 200 s in, 80 frames averaged, lavapipe at 1280x760 without MSAA, cloud container; three runs each. "Before" is this branch with the four changes switched off (the bottom bar not cut, the slopes read from the heights, the ground drawn first), so it differs from main only by the timing itself.

| | Before | After |
|---|---|---|
| GPU ms a frame, three runs | 574.3, 574.9, 545.1 | 527.8, 510.2, 496.7 |
| mean | 564.8 | 511.6 (−9.4%) |
| world at 75% (Balanced or Battery, only when the GPU lags), emulated Retina 2560x1520, MSAA | 3,159 | 2,402 (−24%) |
| frames a second, light scene, cap 60 | 111 (cap ignored) | 60 |

Same picture in the match before and after (screenshots in the project's `screenshots/gpu-half/`); the differences are run-to-run noise and the shadows a touch finer. No change to the simulation.

## Sim memory and six-player speed (2026-11-20)

Each side's walking grid from its first gate was a whole copy of the shared one. Now the grid's layers of cells are held in runs of 4,096 that grids share until written, and shared again after each change wherever they came out alike, so a side's grid keeps only the cells round its own gates. A gate opening or shutting settles the walking areas by racing floods out from it (a gate in a town wall walks the town) instead of numbering the whole map, and a sector that changes alike on several grids is linked once. No change to how battles play out: every golden replay verifies and every benchmark hash is unchanged. Cloud container.

| | Before | After |
|---|---|---|
| 6 General AIs, 60 min, Large Wilds (`match_speed`): sim p99 | 38.87 ms | 6.48 ms |
| the same: worst sim tick | 85.4 ms | 16.6 ms |
| the same: sim ticks over 16.7 ms | 885 | 0 |
| the same: sim heap at its peak | 73.4 MB | 26.5 MB |
| 4 General AIs: sim p99, heap | 8.83 ms, 60.5 MB | 4.34 ms, 24.9 MB |
| 2 General AIs: sim p99, heap | 2.12 ms, 34.7 MB | 2.05 ms, 21.5 MB |
| `gated-towns` stress: gate swing tick, typical and slowest | 20.7 ms, 41.6 ms | 8.7 ms, 17.8 to 21 ms |
| `gated-towns`: heap the six sides' grids add to one | 5.44 MB | 0.93 MB |
| `field-8000pt-2v2` sim heap | 6.86 MB | 6.31 MB |
| `conquest-6p` sim heap | 19.6 MB | 17.6 MB |

Reading a cell costs one more look-up, so the instruction counts rose a little against the baseline (drill +1.4%, pathing-storm +1.7%, field +1.9%); the baseline was kept. The AI minds are unchanged (about 0.9 ms p99 with six, with rare ticks over 100 ms when a General plans): the next place to look for six-player speed.

## Pathfinding overhaul (2026-10-24, restart plan T1)

Routes now use the ground as drawn: a regiment's centre may stand on any open cell (clearance 1, was 3), straight lines are checked exactly, regiments slide along walls instead of stopping, and a long route keeps being walked while the rest is searched for ([10 · Architecture](10-architecture.md#pathfinding)). Linking the route graph searches each sector once instead of once per portal pair, and portals are placed again only near a change. Cloud container; instruction counts under callgrind.

| | Before | After |
|---|---|---|
| `drill` (bench gate, instructions) | 6.45 G | 5.58 G (−13%) |
| `pathing-storm` (bench gate) | 2.93 G | 2.12 G (−28%) |
| `field-8000pt-2v2` (bench gate) | 8.55 G | 7.47 G (−13%) |
| `pathing-storm`, last route handed out | 24 ticks | 11 ticks |
| Building the walking grid, 256-tile ridged map | 1.8 G | 0.93 G |
| `conquest-6p`, a building going up (typical) | 11.3 ms | 7.2 ms |
| `conquest-6p`, a building going up (worst) | 48 ms | 13.6 ms |
| `conquest-6p`, tick p50 | 1.79 ms | 1.15 ms |

Drill p99 on wall clock is unchanged within this container's noise (2.4 to 3.1 ms on both, 1.3 ms on open ground). The baseline was re-blessed to keep the gain; that headroom is for gates (fortifications stage 2) to spend.

## Battle pace (2026-10-18)

Slower fights ([05](05-combat.md#battle-pace)) keep more soldiers alive and locked in melee for longer, so each benchmark does more work over the same ticks. No code got slower; the baseline was re-blessed.

| Scenario (bench gate, instructions) | Before | After |
|---|---|---|
| `drill` (150 a player, 1,200 ticks) | 6.20 G | 6.41 G (+3%) |
| `pathing-storm` | 2.80 G | 2.93 G (+5%) |
| `field-8000pt-2v2` | 8.04 G | 8.69 G (+8%) |

## Fewer looks for friends in the way (2026-10-17)

CI's macOS runner failed the drill's 2 ms p99 budget a few times after the last pass (2.34 to 2.76 ms; the same code has also passed there at 1.2 ms). In the cloud container, the drill's slowest ticks fall in its busiest stretch (ticks 800 to 2,200, blocks crowding through the passes). There a tick paid for about 235 friend-in-the-way checks, each visiting about 50 regiments in the spatial hash, on top of a full route-search budget.

- **Same results, less work:** the overlap test stops at the first axis that rules a pair out (`Block::overlap_over`, also used by crowding); the hash scan's already-seen test stays inline in the loop and walks only the owner slots asked for; each friend's distance is found once for both the range and circle tests. Every hash is unchanged by these: about 5% of the drill's instructions.
- **Fewer checks (changes play, `SIM_VERSION` 12):** a regiment marching in tight ground looks at most every other tick. One waiting behind a friend, or following a friend marching on ahead, looks every 4 ticks; before, a follower that had waited once looked every tick. That halved the checks in the busy stretch (235 to 117 a tick). The ford test crosses as cleanly as before (21 fords: 0.006% of soldiers on water, none stuck; 968 ticks on average against 958).

| Scenario (bench gate, instructions) | Before | After |
|---|---|---|
| `drill` (150 a player, 1,200 ticks) | 7.08 G | 6.20 G (−12%) |
| `pathing-storm` | 3.01 G | 2.80 G (−7%) |
| `field-8000pt-2v2` | 8.42 G | 8.04 G (−5%) |

| Drill, cloud container, slowest tick of each across 3 to 5 runs | Before | After |
|---|---|---|
| p99 | 1.67 to 1.74 ms | 1.45 to 1.5 ms |
| Mean tick, busy stretch | 1.34 ms | 1.13 ms |

**Battle tests that are chaotic:** a fifth of a tile's difference in one regiment's march early on decides some battles. The AI's "holding the ford pays off" test now fights 8 seeds per personality: it held the ford 59 times in 64 before this change and 58 after, against the single seed the test used to run. The scripted Conquest golden no longer orders routing soldiers. It now runs 6 minutes, so its soldiers reach the other side's base even after losing a fight on the way.

**Left for later:** the route-search budget (32,000 work units a tick) is the other half of the slowest ticks. Halving it made the drill no faster, because waiting regiments cost more in other ways.

## Room for the whole block (2026-10-17)

Routes now keep each block's whole width clear of deep water and cliffs, cost more near them, are pulled tight, and blocks queue behind friends and narrow into columns in fords ([10](10-architecture.md#pathfinding)). This is more work for the simulation on purpose, so the instruction baseline (`tools/gc_bench/baseline.json`) was re-blessed in the same PR.

| Scenario (bench gate, instructions) | Before | After |
|---|---|---|
| `drill` (150 a player, 1,200 ticks) | 5.56 G | 7.08 G (+27%) |
| `pathing-storm` | 2.48 G | 3.01 G (+22%) |
| `field-8000pt-2v2` | 7.28 G | 8.42 G (+16%) |

| Wall clock, cloud container, p99 | Before | After |
|---|---|---|
| `drill` (300 a player, 12,000 ticks) | 1.28 to 1.31 ms | 1.76 to 1.97 ms |
| `pathing-storm` | 0.33 to 0.36 ms | 0.44 to 0.67 ms |
| `field-8000pt-2v2` | 0.42 to 0.47 ms | 0.66 to 0.68 ms |

**Where it goes** (drill, share of instructions): the sector search (`nav::Search::sector`) is now 23% (9% before), because a step near the banks costs more and the search looks wider for a roomier way; the friend-in-the-way scan and block overlaps another 17%. **Taken back already:** the wall cost comes from a table worked out once, the room across a block skips ahead by the clearance it finds, and the search finds each cell's weight once per cell instead of once per step; all three keep every hash. **Left for later:** a cheaper heuristic for the sector search near walls (the drill's p99 is within the 2 ms budget, CI's runners measure about two thirds of the container's time).

## The field remembers the fight (2026-10-16)

Fallen soldiers now stay for the whole battle and spent arrows stay where they land ([09](09-art-and-audio.md#animation)). This is presentation only, so the simulation's tick time and every golden replay are unchanged.

**Memory:** the fallen are 24 bytes each, up to 32,768 (768 KB, over five times the grand battle's 6,052 soldiers). Stuck arrows are 24 bytes each, up to 24,576 (576 KB). Both live in the `present` tag, about 1.3 MB in all.

**Draw cost:** only what the camera or the sun can see is drawn. A body lying down uses one level of detail coarser than a standing man at the same spot, and a plain 10-triangle box past the coarsest model. An arrow is two boxes. The living have first claim on the renderer's room for soldiers, and the arrows come last, into whatever box room is left.

**Measured** with a temporary timer around the two push functions (since removed), in the cloud container, release build, on a sandbox scene with the camera over the dead. The container has no GPU, so only the CPU side is measured here; the frame rate there comes from software rendering and says nothing about a real graphics card.

| Case | Corpses pushed, per frame | Arrows pushed, per frame |
|---|---|---|
| Empty field (before) | 0.8 us | 0.2 us |
| 6,052 fallen and 12,000 arrows, all around the camera | 301 us | 262 us |
| Worst case: 32,768 fallen and 24,576 arrows, all around the camera | 1.65 ms | 0.6 ms |

The worst case is a pile far thicker than any real battle makes, and its 2.3 ms together is over the 1.0 ms presentation line (though well inside the frame's slack). A real field is mostly out of view, and the cost falls with it. To be checked on real hardware: if the GPU side of 30,000 lying bodies in one view proves too dear, lower `MAX_CORPSES` or raise `CORPSE_LOD_BIAS` in `gc_game`.

## M1 pass (2026-10-15)

**Where it was measured:** the `drill` benchmark (four players with 300 regiments each on the ridged map), 3,000 ticks under Valgrind's callgrind, counting instructions. That count is exact and repeatable, unlike wall-clock time in the shared cloud container. Wall-clock numbers below are the median of several runs and move by ±15% between runs.

**How tick time moved through the day** (drill p99, cloud container, each merge on main):

| Main after | Drill p99 |
|---|---|
| LAN step 3 (#34) | 0.99 ms |
| Weapon room (#35) | 1.04 ms |
| Duels (#37) | 0.97 ms |
| Ambushes (#38) | 1.11 ms |
| AI room to fight (#39) | 0.96 ms |
| Push-through (#31) | 1.37 ms |

Push-through added about 40%, close to the 1.35× its PR measured. The budget is 2 ms.

**Top three costs of a drill tick** (share of all instructions, including world creation):

| # | Cost | Share | What it is |
|---|---|---|---|
| 1 | `Combat::friend_in_the_way` neighbour scan | 18.6% | Each marching regiment in tight ground looks for a friend holding its ground in the way (the ford and pass queue) |
| 2 | `Combat::crowding` neighbour scan | 9.6% | Each regiment finds the friends its block overlaps (push-through and disorder) |
| 3 | `nav::Search::sector` | 9.2% | Route searches across the portal graph |

**Fixed in this pass:** number 1 searched every grid cell within its reach plus the radius of the largest regiment on the map. It now searches only the cells a friend it could count can be filed in: its reach, plus one tile, plus the look-ahead, plus the furthest any regiment can step this tick (the grid is filled before anyone moves; a debug assertion checks the step). The same friends are found, so the drill and every golden replay keep their hashes.

| | Before | After |
|---|---|---|
| `friend_in_the_way` | 3.84 G instructions | 2.43 G (−37%) |
| Whole tick | 17.71 G | 15.63 G (−12%) |
| Drill p99, wall clock | 1.37 to 1.45 ms | 1.19 to 1.25 ms |

**Left for later:** number 2 (crowding) already looks only under each regiment's own circle; making it cheaper means caching overlaps between ticks. Number 3 belongs with the pathfinding work in M3, when Conquest maps add buildings to route around.

## Six players on a 768-tile map (2026-10-17, Conquest step 6)

**Where it was measured:** the new `conquest-6p` bench (`gc_bench --scenario conquest-6p`): six players with 100 regiments each on a 768-tile ridged map in a Conquest match played in fog of war, 230 buildings laid one a tick at the start, 6,000 ticks. Cloud container, wall clock; instruction counts under callgrind for the breakdowns.

**Two costs that only show on big maps, found and cut:**

| | Before | After |
|---|---|---|
| A building going up (typical tick) | 21 ms | about 5.5 ms |
| A building going up (worst tick) | 220 ms | 10 to 17 ms |
| Tick p50 in fog of war | 2.5 ms | 0.87 ms |
| Tick p50 without fog | 0.42 ms | 0.44 ms |

- **Laying a building** renumbered the walking grid's areas with a flood fill over the whole map (about 650 M instructions on a 768-tile map). Areas are now renumbered near the building when that can be told from a box a sector round it (comparing the box's pieces before and after, so an area that only meets itself beyond the box is no reason to look further), and in two quick passes over the map when it can't (two areas joined, or a wall cutting a piece in two that both run on out of the box); links are made again only in sectors where a cell may have opened or shut. What a building costs now is mostly the searches in the sectors round it, and placing portals across the whole map (about a tenth).
- **Fog of war** had every regiment test every building each tick (600 × 230), and search 32 tiles round it every tick. Buildings are now sorted into 32-tile cells each tick and only nearby cells are tested, and each regiment and building looks round it once in four ticks (five times a second, each on its own tick; a sighting lingers 3 seconds anyway).

**Left for later:** the sim heap is 22.4 MB on a 768-tile map with room for 1,536 regiments (the walking grid and its copies), over the 8 MB budget set for 256-tile maps; budgets for big maps, and a CI run of this bench, come with the six-player soak. Placing portals only near the change, and keeping the next free area number instead of finding the highest when a pocket is cut off, are both in `nav.rs` and left for its owner.

## Six-player Conquest soak and razed bases (2026-10-17, Conquest step 6b)

**Where it was measured:** the new Conquest soak (`cargo test --release -p gc_game conquest_soak -- --ignored --nocapture`): an hour of game time on a 768-tile Land: Mixed Conquest map, six scripted sides that gather, build, train and attack in fog of war until bases fall. Cloud container, wall clock.

**Memory:** sim heap 25 to 26 MB all hour, all heap about 47 MB, process 57 MB (79 MB at the OS's peak). Nothing grew over the hour. That is far under the 6 GB budget; the renderer's share is measured in the game.

**A stutter found and cut:** when a side is put out, all its buildings come down in the same tick, and each one updated the walking grid on its own (placing portals across the map and linking again each time).

| | Before | After |
|---|---|---|
| Tick a base of 11 to 16 buildings is razed in | 100 to 140 ms | 25 to 33 ms |

Buildings coming down together are now grouped by where they stand (any that fit in a box 64 tiles across) and each group updates the grid once. Grids come out the same as a fresh build (a test checks), and no golden replay changed; SIM_VERSION went to 13 because routes near a razed base are searched again by group, which can differ from building by building.

**Big-map gates:** `conquest-6p` is now gated in CI with budgets of its own: tick p99 ≤ 5 ms and no allocations outside the ticks a building goes up in (2.7 to 3.7 ms here), each such tick ≤ 40 ms (18 ms at worst here), sim heap ≤ 48 MB (22.4 MB).

**Left for later:** many buildings destroyed by hand in one tick (several `RemoveStructure` orders) still update the grid one by one; only a side going out is batched.

## Charges that plough in (2026-10-24)

The instruction-count baseline was re-blessed: drill +3.5%, pathing storm +0.4%, field-8000pt-2v2 +5.0% (just over the 5% gate). Part of it is the plough's own work (a few integer operations on the tick a charge lands, and a `Regiments::plougher` check per regiment per tick in `push_lines`, `follow` and `close_up`); the rest is the battles playing differently, with ploughed regiments driven back and their chargers following, so more blocks move and look for routes (route search, `nav::Grid::sector_costs`, is a quarter of the 8000-point run). Tick budgets in `gc_bench` are unchanged and still met.

## Sim heap headroom: area numbers in 16 bits (2026-10-31)

**Why:** `field-8000pt-2v2` had filled its 8 MiB (8,388,608-byte) sim heap budget: 8,372,668 bytes on main, and 8,388,564 (44 bytes under) with the pathfinding overhaul, PR #333, and several features waiting to land need sim memory.

**Where the heap went** (the grand battle's world as it starts, by allocation site): the walking grid's per-cell arrays were 4.7 MB of the 8.4 MB, since a 384-tile map is 768 × 768 cells. Each cell held its cost, ground cost, buildings and clearance in a byte each, and its connected area in a `u32`: 2.36 MB on its own. Then the event list (0.54 MB), the terrain's per-tile layers (0.59 MB), the portal graph and search room (about 1 MB), combat's blow list (0.25 MB) and the regiment table (about 0.3 MB).

**The change:** area numbers are held in 16 bits (`nav::reblock::Areas`), and numbering the whole map runs over the cells at their own width, with no check per cell. A real map has a few hundred areas (354 on the grand battle's, from 1,199 first-pass labels), far under 65,535. Ground cut into more pieces than that (only made-up maps, such as open cells a cell apart) is numbered in 32 bits instead, and narrows back the next time it is numbered with few enough. Numbering near a building that would give out a number past 16 bits numbers the whole map again from 1 instead. Areas are only ever compared, so routes are the same: every golden replay plays as recorded, with no re-bless.

| | Before | After |
|---|---|---|
| `field-8000pt-2v2` sim heap | 7.98 MiB (8,372,668 B) | 6.86 MiB (7,193,020 B) |
| the same, on top of #333 | 8.00 MiB (8,388,564 B) | 6.87 MiB (7,208,916 B) |
| `conquest-6p` sim heap (768-tile map) | 24.14 MiB | 19.64 MiB |
| Instructions (drill / storm / field) | | +0.13% / +0.40% / +0.22% |
| `conquest-6p` laying, typical / worst | 6.6 / 13.1 ms | 6.3 / 11.9 ms |

**Left for later**, if more room is needed: the event list is sized for every regiment's four events at once (0.54 MB); `Grid::ground` copies `cost` everywhere nothing stands (0.59 MB); the portal links grow by doubling and keep the slack (about 0.2 MB).


## Every soldier a body, stage 0: what bodies would cost (2026-11-29)

**Why:** option C ([28 · Every Soldier Fights](28-soldier-combat.md#build-stages), stage 7) makes every soldier a body in the simulation. Before any battle changes, stage 0 measures what that would cost on today's battles. `gc_bench --bodies` (`tools/gc_bench/src/bodies.rs`) moves the men of every regiment near a fight as bodies after each tick, beside the real simulation, and nothing feeds back: the final hashes are unchanged.

**What the probe does each tick:** a regiment wakes when it is in melee, charging or ploughed into, or (looked at every fourth tick) an enemy block comes within 4 tiles of its own, and stays awake 3 s after; asleep, its men stand on their slots and cost nothing. Each awake man is steered to his slot (damped, at up to twice his unit's pace). Men whose block comes within a tile of another block are sorted by the 1-tile cell they stand in; each pair from different regiments in the same or neighbouring cells is looked at once, pushed apart if they overlap (shared out by weight: Light 1, Medium 2, Heavy 4, with no square root), and marked as fighting if they are foes in reach. Men of one regiment are kept apart by their slots, not by pushing. All in the simulation's fixed point and in a fixed order.

| Cloud container, 2026-11-29 | Grand battle (`field-8000pt-2v2`) | Six-player Conquest (`conquest-6p`) |
|---|---|---|
| Tick p99 now | 0.59 to 0.61 ms (budget 2.0) | 2.3 to 2.5 ms (budget 5.0) |
| Bodies awake at most | 3,798 of 6,005 | 3,286 |
| Men with an enemy body in reach at most | 1,227 | 578 |
| Bodies p50 / p99 | 0.18 / 0.52 ms | 0.24 / 0.36 ms |
| Bodies' memory | 1.04 MB | 1.06 MB |
| The same with every man a body all the time (`GC_BODIES_ALL=1`), p99 | 0.67 ms | 1.17 ms (p50 0.62 ms; 12,476 bodies) |

**Against the plan's gate** (at most 0.6 ms p99 in the grand battle, 1.5 ms in Conquest, 1 MB): time passes in both; memory is right at the gate. The probe keeps a body for every regiment slot (32 per slot) and a few working lists; the real thing can keep bodies only for awake regiments.

**Where the time goes** in the grand battle (whole run): the pair loop 0.36 s, steering 0.12 s, the sort 0.09 s, waking 0.07 s. Three things halved the first version's 1.4 ms p99: each pair looked at once (a man's own cell, the cell to his right and the three below, all found once per cell from the sort), skipping pairs within one regiment, and the wake look staggered over four ticks.

**Not in the probe**, so the real cost is higher: bodies against walls, water and buildings; men re-slotting into gaps; volleys landing on bodies. The figures are an estimate of the part that grows with the crowd.


## Every soldier a body, stage 1: the bodies' cost in real battles (2026-11-29)

**Why:** stage 1 of option C ([28 · Every Soldier Fights](28-soldier-combat.md#build-stages)) gives every man of a regiment in a fight a body of his own (`gc_sim/src/bodies.rs`). That is new work in every tick with a melee, on purpose, so the instruction baseline is blessed again with this PR.

**What was cut first:** the first version woke every regiment whose block overlapped a friend's, marching ones too, and looked for that overlap for every regiment: +51% / +41% / +50% instructions (drill / storm / field). Now only a regiment in a fight (in melee, charging or ploughed into) wakes or looks, and each awake block's slot positions are worked out with its turn looked up once: +4.6% / +9.3% / +15.7%.

| Cloud container, 2026-11-29 | Before (main #453) | Stage 1 |
|---|---|---|
| `field-8000pt-2v2` tick p50 / p99 | 0.22 / 0.60 ms | 0.27 / 0.60 ms (budget 2.0) |
| `field-8000pt-2v2` sim heap | 6.53 MB | 7.09 MB (budget 8) |
| `conquest-6p` tick p99 | 2.3 to 2.5 ms | 2.26 ms (budget 5.0) |
| Instructions (drill / storm / field) | | +4.6% / +9.3% / +15.7% |

**Where it goes** in the grand battle (callgrind, whole run): pushing pairs of men apart 0.8 billion instructions, easing and gathering the awake men 0.65 billion, looking for an overlapped friend 0.08 billion. The heap grows by a body for every slot (0.4 MB) and the working lists (0.17 MB). Stages 2 to 4 add enemies to the same pass, so the pair loop is the part to watch.


## Every soldier a body, stage 4: routs and volleys on bodies (2026-11-29)

**Why:** a routing regiment stays awake and its men scatter as bodies; a rout's men are pushed only by the men of whoever has caught up with it (pushing every rout's men against everyone cost +5.0% in the grand battle, this way +2.7%); blows on a rout look for the nearest man, and volleys count the men under them. **Cost:** within the gate, no bless: drill +1.87%, pathing storm +2.05%, grand battle +2.72% instructions. Grand battle tick p99 1.21 ms on this container (budget 2.0), sim heap 7.20 MB of 8; six-player Conquest p99 4.52 ms (budget 5.0), heap 18.5 MB.

## Every soldier a body, stage 3: charges by momentum (2026-11-29)

**Why:** a charge's men now run on into the ranks as bodies in place of the scripted plough timer. **Cost:** within the gate, no bless: drill +0.78%, pathing storm +1.34%, grand battle -0.92% instructions. Grand battle tick p99 1.0 ms on this container (budget 2.0), sim heap 7.20 MB of 8.

## Every soldier a body, stage 2: enemies, gaps and wrapping (2026-11-29)

**Why:** stage 2 of option C adds the foe a regiment is locked with to the bodies' pass (its men and the foe's push each other), sets men off from where they stood when slots move, and steers the front two ranks round the ends of a shorter line. More work in every melee tick, on purpose, so the instruction baseline is blessed again with this PR.

| Against stage 1 (main #455) | Instructions | Tick p50 / p99 (cloud container, slower than the stage 1 one) |
|---|---|---|
| `drill` | +6.6% | |
| `pathing-storm` | +3.2% | |
| `field-8000pt-2v2` | +8.2% | 0.38 / 1.08 ms on main, 0.49 to 0.59 / 1.14 to 1.35 ms here (budget 2.0) |
| `conquest-6p` | | p99 4.17 ms on main, 4.80 ms here (budget 5.0) |

Sim heap in the grand battle 7.17 MB (budget 8): each body gained a byte for the slot a man stepped up from. This container ran main's six-player Conquest at 4.2 ms p99, against 2.3 ms on the one stage 1 was measured on, so the absolute times are this machine's.

## Route searching back to its 0.4 ms (2026-11-30)

**Why:** on 2026-11-30 the drill's p99 tick went over its 2 ms budget on CI's Linux runner on main (2,015 µs), and on Windows on #461 (2,043 and 2,054 µs). Almost every tick in the slowest 1% was one where the drill orders every regiment at once (every 10th tick, in the first 2,000 ticks). Such a tick cost 14.1 million instructions, against 9.7 million for the ticks between. Of the extra 4.4 million, 3.4 million went on route searching: about 16 searches in the tick, roughly 0.65 ms, against the 0.4 ms pathfinding share in [12](12-performance.md). Option C's bodies add about 19% to an ordinary early tick, spread over every fighting man. Two speedups that gave the same results were tried and saved nothing measurable, so the cut came from the searching.

**Change:** `nav::WORK_PER_TICK` 32,000 to 20,000 work units a tick on a 256-tile map. Route smoothing was already counted in that work. A map wider than that, short of 512 tiles, gets as much more as it is wider (25,000 at 320 tiles, 35,000 at 448), because its routes are longer. Big maps keep 64,000. This is a sim change: the searches a tick doesn't fit wait for the next.

| Drill, 2,000 ticks (callgrind) | 32,000 | 20,000 | 16,000 |
|---|---|---|---|
| Instructions in an order tick | 14.1 M | 12.7 M (-10%) | 12.1 M (-14%) |
| `pathing-storm` route wait (budget 40 ticks) | 19 ticks | 29 ticks | 34 ticks |
| `pathing-storm` standing (until the last one set off) | 4 ticks | 5 ticks | 6 ticks |

The same storm (4 players with 30 regiments each, ordered across the map at once) on wider maps, measured with a throwaway scenario. Last own route / last to set off, in ticks:

| Map | 32,000 everywhere | 20,000 everywhere | 20,000 scaled by width |
|---|---|---|---|
| 320 tiles | 21 / 5 | 31 / 7 | 27 / 6 |
| 448 tiles (Medium Conquest) | 31 / 7 | 46 / 10 | 30 / 7 |
| 448 tiles, 60 regiments each | 59 / 14 | 89 / 21 | 56 / 13 |

The drill's p99 in the full pre-PR check on this cloud container came to 1,964 µs, against 2,400 to 2,600 µs here before the change. Its route queue peaks at 15 waiting, as before: the line checks each order makes before queueing a search come out of the same budget, and they do not crowd the searches out.

**What it costs players:** when 120 regiments are ordered across a 256-tile map at once, the last of them gets its own route 10 ticks later than before (half a second). Each of them still sets off within 5 ticks, on a route lent by a neighbour ([10](10-architecture.md)). A single order is searched in the tick it is given, as before.

**Instruction baseline re-blessed** in the same PR (#461). Against the old baseline, which was older than all of option C, the counts were: drill +1.6%, pathing-storm +3.5%, field-8000pt-2v2 +5.1%. That's option C's bodies, archers leading their targets, and searches that now wait a tick for room.

**Far meshes for soldiers' levels 2 and 3** (RENDER-3; the models pack re-baked). Mean of the 55 soldier models, level 2: 1,610 triangles and 2,851 vertices before, 1,041 and 1,379 after; level 3: 1,097 and 2,075 before, 600 and 870 after (`gc_artbake --table`). Levels 0 and 1 are unchanged. Pack 88,836,176 to 89,338,720 bytes.

## Route links for a seventh of the work (2026-12-24)

**Why:** in `conquest-6p` over its first 1,500 ticks 35% of all instructions went to `nav::Grid::sector_costs`, which works out what it costs to walk between the portals of one 32 x 32-cell sector: once for every sector as the match starts, and again for the four or so round each building that goes up (230 in that time).

**Change, with the same links to the last unit of cost:**

- Two portals with nothing but the sector's cheapest ground in the box between them are not searched for: no way beats the straight one. A table of sums answers that in four reads.
- The rest are searched with a ring of 8,192 buckets by cost in place of a heap, over weights in a frame of shut cells, so no step checks for the sector's edge.
- A building going up copies the links of every sector it didn't touch in one go when their nodes kept their numbers.

| Instructions (callgrind), 1,500 ticks | Before | After |
|---|---|---|
| `conquest-6p` | 36.5 G | 25.0 G (-32%) |
| `field-8000pt-2v2` | 7.77 G | 5.93 G (-24%) |
| `sector_costs` alone, in `conquest-6p` | 12.8 G | 1.87 G |

Both end on the same state hash as before. A test checks the costs against a plain search that only stops when nothing changes, on open, broken and narrow sectors.

**The drill** also picks the regiment it orders without building a view of every regiment (its own bookkeeping was a tenth of its count).
