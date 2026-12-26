# 12 · Performance Budgets and Hill Climbing

Performance is a feature with tests. The numbers that CI can measure are checked on every build, and a regression fails the build. The other numbers here are targets; see [Gates in CI](#gates-in-ci) for what is checked.

## Reference hardware

| Tier | Mac | Windows |
|---|---|---|
| **Low** (must hit targets) | MacBook Air M1, 8 GB | Laptop with Intel Iris Xe or AMD Radeon integrated graphics, 8 GB |
| **Mid** | MacBook Pro M2/M3 Pro | Desktop with GTX 1660 / RX 6600 class GPU |

If a friend's machine is older than the low tier, the Battery preset is the safety net.

## Headline targets

| Metric | Target | Hard ceiling | Stretch |
|---|---|---|---|
| Peak memory, 6-player Warfield, 60 min | **≤ 6 GB** | 6 GB | |
| Frame rate, low tier, 1080p, big battle | 60 fps | 45 fps | 60 fps at High preset |
| Frame rate, mid tier, 1440p | 144 fps | 90 fps | |
| Sim tick, 6-player late game, low tier (p99) | **≤ 2 ms** of the 50 ms tick | 5 ms | 1 ms |
| App launch to main menu | ≤ 1 s | 2 s | |
| Lobby start to first frame of match | ≤ 3 s | 5 s | ≤ 1.5 s |
| Executable size | ≤ 15 MB | 25 MB | |
| Install size (all assets) | ≤ 250 MB | 400 MB | ≤ 150 MB |
| Network per client (busy) | ≤ 3 KB/s | 10 KB/s | |
| Replay size per hour | ≤ 150 KB | 500 KB | |

**Memory budget decided 2026-10-12:** the original target was 160 MB. Measuring M0 on Mario's MacBook (Apple M4) gave about 190 MB, of which about 120 MB is what macOS and the GPU driver charge any Metal window at Retina resolution (measured with a bare Metal program that only clears its window) and about 50 MB is wgpu's own overhead. Mario was happy with that usage and set a 4 GB ceiling for the whole game instead. **Raised 2026-10-16:** Mario raised the ceiling to **6 GB** and the largest match to six players.

"Memory" means the process's physical footprint as the OS reports it (Activity Monitor on Mac, working set on Windows), **including GPU allocations** on Apple Silicon's unified memory. GPU driver overhead that we cannot control is measured and reported separately so it doesn't hide our own regressions.

## Memory budget

**Hidden windows (fixed November 2026):** a Mac skips every frame while the game's window is hidden (covered by another window, minimised, or in another Space), and the game asked for the next frame at once, thousands a second. Each frame's uploads (particles, instances, lights, the fog map) still went to the GPU queue, where wgpu keeps each in a staging buffer until the next submit, and a skipped frame submitted nothing: the process grew by hundreds of MB a second, to the 7 to 9 GB Mario saw. Now a skipped frame still submits its uploads (`Renderer::skip`), and the game waits a 60th of a second before the next. The smoke run's hidden frames guard both.

**Drawing into an image (December 2026):** with `GC_SHOT` the renderer draws into an image, not the window, and nothing made the game wait for the GPU: it ran up to Metal's limit of 4,096 command buffers ahead, and a battle that holds 4.6 GB read as 8.8 GB. Each frame now waits for the one before it (`Renderer::image_frame`). Memory read in a `GC_SHOT` run before this is too high.

**Loading a match (November 2026):** the models and their textures (about 350 MB on the GPU) were written all at once, and wgpu stages every write until the next submit, so a match load held two extra copies and peaked about 300 MB above where it settled (1.6 GB against 1.3 GB in a Linux Recruit battle). They now go up 32 MB at a time (`gc_render`'s `Uploader`), and the peak is where it settles.

**Only the art a match shows (December 2026):** all the models together are 2.3 GB, and every match held them all. Now each family of models (a building with its stages and pieces, a unit) is read from the art files when a match first has a use for it, by threads of its own, and copied to the GPU 4 MB a frame ([52](52-model-deliveries.md), "How it works"). The first 600 frames of a four-player match on an M4 peak at about 2.5 GB, from 3.6 ([perf log](perf-log.md)).

The target is that the whole game stays under **6 GB** on the largest map with six players at maximum supply. Apart from the simulation's heap gate and the AI target below, there are no per-subsystem limits inside that ceiling; instead each subsystem is tracked so growth is visible:

| Subsystem (tag) | Main contents |
|---|---|
| Code and static data | Executable, static tables |
| Simulation (`sim`) | Entity pools, nav grid, route plans, vision (fog of war) state |
| Map, CPU side (`map`) | Heightmap, tile layers, nav sectors, decals |
| Renderer, CPU side (`render`) | Renderer setup and scenery. GPU memory is not tagged: terrain material arrays, meshes, bone animation textures (about 0.6 MB for the five M1 models), the skinned soldier vertices (6 MB at the start, growing with what frames need to at most 96 MB), the scenery models (a few MB) and instance buffer (1.5 MB), colour, depth, shadow and post buffers are counted by `Renderer::gpu_bytes` instead |
| Presentation (`present`) | Soldier puppets, instance buffers, interpolation, the fallen (up to 768 KB) and stuck arrows (up to 576 KB) |
| Audio (`audio`) | Effects, music stream buffers, mixer |
| UI (`ui`) | Layout scratch, text cache |
| Network and replay (`net`) | Rings, turn buffers, replay writer |
| AI (`ai`) | Host only: each AI's beliefs, influence maps, terrain analysis and scratch worlds for rehearsal (target: ≤ 16 MB per AI player, not gated yet) |

Each tag is tracked live by the tagged allocator. GPU memory is not: there is no allocation wrapper on the graphics device, so the renderer adds up the sizes of the buffers and textures it creates (`Renderer::gpu_bytes`). That total is for display only (the dev overlay and the window title), and it leaves out what the driver adds for itself and a few small buffers. The simulation keeps its own tight limit (under 8 MB, gated in `gc_bench`) because snapshot size will drive rejoin and desync recovery once snapshots exist, not because of the memory budget.

## Time budget

### Frame (low tier, 60 fps = 16.6 ms)
| Work | Budget |
|---|---|
| Input, UI build, camera | 0.5 ms |
| Presentation (puppets, interpolation) | 1.0 ms |
| Render encoding (CPU) | 1.5 ms |
| GPU: shadow pass (scenery's share: 0.4 ms, trees and big rocks only, at level 2 or coarser) | 1.5 ms |
| GPU: main pass (scenery's share: 2.0 ms; target, not yet measured on a real GPU) | 7.0 ms |
| GPU: UI and post | 1.0 ms |
| Slack | 4.1 ms |

### Graphics tiers (2026-11-29)

*Since 26 December 2026 there are two tiers, High and Ultra, and every setting draws the same look (next section). What follows says what the stages cost when Battery and Balanced still had a plainer picture of their own.*

The Graphics preset also picks how much the picture costs (`gc_render::Tier`, see [31 · Surface detail](31-surface-detail.md#water-stage-1-the-tiers-and-a-rebuilt-shore-2026-11-29)). Battery and Balanced draw what they drew before and may not get slower; High adds the looks that are a few ALU a pixel and one lookup, Ultra the ones that cost more, and since 2026-12-01 both are held to the frame time by a governor (it switches the heaviest looks off, one at a time, never the resolution; see [31](31-surface-detail.md#air-light-and-colour-stage-3-2026-12-01)), so a tier's cost is no longer only a promise to a GPU with room. The governor's last step on Ultra (down to High's looks) drops the Ultra ground arrays, and a later restore uploads the BC7 pack again and rebinds the world in one frame: a hitch of a fraction of a second at the moment it finds room (the arrays are not kept resident because they are most of Ultra's memory). The rule for adding a look: gate it on the tier uniform (not a pipeline), measure Balanced against the same `origin/main` (equal or faster), and put the High and Ultra numbers in the doc that describes the look. Water in stage 1: Balanced equal or faster than before (the ground under deep water is not worked out), High and Ultra inside the 3 to 4% noise of lavapipe on a view with a lake. Ultra textures in stage 1 ([31](31-surface-detail.md#ultra-textures-stage-1-2026-11-29)): `assets/terrain-ultra.pak` (36.35 MB, 13 BC7 kits) is embedded in the executable (295.8 to 332.2 MB) but uploaded only on Ultra (+34.7 MiB of GPU memory; High, Balanced and Battery unchanged: High and Balanced inside lavapipe's noise of main's frame time, and six of nine checked views pixel for pixel main's, the other three inside main's own repeat noise). On lavapipe at 1280x720 with a moving camera (`--no-kept-ground`, the honest number) the Ultra ground makes a frame about 1.5 to 1.8 times (first person) and 1.8 times (strategy view) main's Ultra frame, not the plan's 1.3; with the ground kept and the camera held still first person is 1.3 to 1.5. The ratio rises with the resolution, because the far fade is in texels a pixel: **5.1 times at 2560x1440** (4.8 s a frame), the first version's cost. Ultra textures in stage 2 ([31](31-surface-detail.md#ultra-textures-stage-2-2026-11-30)), the relief from the kits' heights near the eye (parallax, cavity occlusion, rock offset; `--ultra-relief off` is the dev switch, a globals lane and not a pipeline): inside a zone of pixels under 0.01 to 0.03 tile (a 720-line image's measure, scaled by the world's height, so the zone is the same share of the screen at every resolution: a first-person view's nearest 4 to 5 tiles) and of an eye under 3 to 5 tiles over the ground, a ground pixel adds 3 to 10 level reads typically and 16 worst case on top of stage 1's 2 to 18, a rock plane 1 to 2; outside the zone nothing. A hero's eye (1 to 2.5) is inside the eye window, the strategy camera's closest zoom (7 tiles up) is outside, so the **strategy camera pays nothing, at any resolution**. On lavapipe with a moving camera first person costs 1.55 times the same Ultra frame with the relief off (1,434 against 928 ms at 1280x720, 3,306 against 2,129 ms at 2560x1440), a whole screen of full-strength pixels (looking down, upper bound) 1.76 and 1.92 times, and the strategy view at 14 tiles 0.97 (720p) and 1.04 (1440p, inside the spread of 4%); High, Balanced and Battery are stage 1's. Those figures are lavapipe's software BC7 decode and not real-GPU numbers: the cost on a Mac, at the size he plays at, is still to be measured (a base Apple GPU at native resolution plausibly adds several ms to stage 1's Ultra cost), and Ultra stays out of the menu until a frame-time governor exists (it does since 2026-12-01: the governor's first step then took the bark's reach in from 35 to 16 tiles; it is now the fourth, after the shafts, the near shadow map and the soft shadows). Ultra textures in stage 3 ([31](31-surface-detail.md#ultra-textures-stage-3-2026-12-01)), rock and bark: `assets/scenery-ultra.pak` (19.57 MB, 7 BC7 kits) is embedded (exe 332.2 to 351.9 MB, the hard ceiling is 400 MB) and uploaded only on Ultra as layers 13 to 19 of the ground's arrays (+18.6 MiB of GPU memory, 519.3 to 537.9 MiB); the repository grows by the pack once (19.6 MB, baked once). Terrain rock is 2 to 6 reads a plane and up to three planes (about 6 on a steep pixel far off, up to 18 at the worst), and where two kits are read (land borders and the high meadow and forest; the highland and the waste are one kit) twice that, so a rock-fringe pixel can reach about 70 instead of 52; bark is 4 reads, as before, with the height and occlusion in the same reads, and none beyond 35 tiles; High, Balanced and Battery are unchanged (pixel for pixel main's on four views; a second Ultra scenery pipeline is made with the ground's). On lavapipe, first person on Ultra is **1.60 times** main's Ultra frame (1,495 to 2,399 ms, all of it the scenery pass's bark: 1,024 px BC7 against the Standard bark's small textures), the strategy view at its closest zoom 1.00, but a pitched strategy view at 35 tiles over a pine highland 1.15 (1.45 before the Ultra bark's reach was cut to 35 tiles) and eye height over the highland cliffs 1.36; not measured on a real GPU. Ultra textures in stage 4 ([31](31-surface-detail.md#ultra-textures-stage-4-2026-12-01)), buildings and soldiers: `assets/detail-ultra.pak` (15 classes at 512 px BC7; 14.1 MB then, with 55 class maps for the first soldiers, and 10.5 MB since those were taken out) is embedded (exe 352.0 to 366.1 MB, ceiling 400 MB) and uploaded only on Ultra (+13.4 MiB of GPU memory, 511.5 to 525.0 MiB; High unchanged at 458.2); the textured soldier kind has its own Ultra entry and pipeline, and High and Balanced are pixel for pixel main's (AE 0 on a highland and a forest view at both; Battery does not run the new pipeline and was not diffed), and the pack, module and pipeline stay resident on High once Ultra has made them, so a governor step between the two does not compile again. Reads a pixel: 5 to 7 typically as the Standard kind, up to 8 more for the steep parallax inside 2.5 to 4 tiles of the eye (worst case 15 a two-class building pixel, 14 a unit). On lavapipe at 1280x720 (three runs a cell) a hero's first-person view and the strategy view are **1.00** of main's Ultra and High frames (the textured kinds are few pixels in them), and a building or roof filling the screen at the eye is **1.29 to 1.34** (showroom wall 2,535 to 3,407 ms, roof 2,390 to 3,090 ms); the first run of each cell is 30 to 70% slow on this shared machine and is listed and left out of the ratios. Not measured on a real GPU. Living ground (stage 2, High and Ultra only; see docs/31): one 512 by 512 R8 contact map redrawn only when the scenery changes (at most once in twenty frames) or the camera's focus leaves the middle 80 tiles, an RGBA8 ecology texel a tile baked at `set_terrain`, about 2.6 MB of GPU memory on a 256 tile map (the map and its 2 MiB occluder buffer 2.36 MB, the ecology texture 4 bytes a tile); on lavapipe whole-pass cost is +3% on High and +10% on Ultra at the strategy view (three runs a cell, [31](31-surface-detail.md#living-ground-stage-2-2026-12-01)), Balanced and Battery unchanged (no contact pass, no new taps). Fire, smoke, heat and light (stage 4, [31](31-surface-detail.md#graphics-stage-4-fire-smoke-heat-and-light-2026-12-02)): Battery and Balanced unchanged (the Standard shader text is main's). High and Ultra are budgeted by the screen their fire covers, not by its particle count (a tongue is a big quad and every pixel of fire runs the blackbody ramp): `high_fire_covers_no_more_screen_than_standards` holds each fire recipe within 1.25 times Standard's coverage. The smoke's light loop runs for each corner of a puff, so only smoke born in a fire looks at every light and other puffs at the first eight; the heat haze is one compare in the composite with no source. Memory: High's RGBA particle atlas is 1.33 MiB (128 texel pictures, mips included), Ultra's 5.33 MiB (256 texel, replacing it), counted live in `Renderer::gpu_bytes` as they are made; `Globals` +512 bytes (`lights_extra`), the composite's `Grade` +192. No real GPU has timed any of it.

Graphics stage 5 (ground marks, soldier hems, foliage lighting and wind; see [31](31-surface-detail.md#graphics-stage-5-the-battlefield-remembers-2026-12-02)) is High and Ultra only, with the marks map at 4 MB on High and 16 MB on Ultra (the 16 MB stays resident after a governor step down from Ultra to High, and going from High to Ultra starts a fresh, empty map); on lavapipe the Ultra battle scene measured about 1.04 times the base Ultra frame and High about 1.09 (means of three runs, inside the 8 to 10% run-to-run spread, so a bound and not a figure; not a real-GPU number, and the Mac cost is unmeasured), and the marks are the governor's ninth Ultra step (since stage 6). Graphics stage 6 (Ultra shadows and light shafts; see [31](31-surface-detail.md#graphics-stage-6-ultra-shadows-and-light-shafts-2026-12-02)) adds an 8 MiB near shadow map and a twelve-step shafts march on Ultra only, and the governor sheds the shafts first and the near map second. On lavapipe (two Ultra runs per cell) the frame is 1.13 times the base's in a battle, 1.03 in first person (which has no marched shafts) and 1.32 in a wild view toward the golden-hour sun, where the shafts are strongest; the near pass alone is about 6% of the frame in all three, and High is the same code as before (0.95 to 1.01, noise). Lavapipe overstates a real GPU's cost and the Mac cost is unmeasured; see [31](31-surface-detail.md#graphics-stage-6-ultra-shadows-and-light-shafts-2026-12-02) for the table.

### The look at each setting (2026-12-25)

Every Graphics setting draws the same look: the textured ground, the new sky, water, weather, trees and models. (Before, only Ultra had the ground, and Battery and Balanced fell back to the painted sky.) A lighter setting draws it smaller, thinner and with coarser maps. `gc_render::Spend` (`quality.rs`) holds the dials and `resolution.rs` says what each setting gets; `GC_SPEND=SHED,SIZE,BLADES,PLANTS,FIGURES,SHADOW_HALVED` tries another set in one run.

| | Battery | Balanced | High | Ultra |
|---|---|---|---|---|
| World drawn at, each way, before the frames are gathered | 50% (down to 40%) | 55% (down to 40%) | 60% | 67% |
| Ultra's extras (near and soft shadows, sunbeams, soldier and bark detail, relief) | none | none | relief | all |
| Grass blades near the camera | none | 25% | 60% | all |
| Grass plants, flowers and pebbles | 40% | 60% | 80% | all |
| Size a figure or tree counts as when its detail is chosen | 50% | 60% | 80% | 100% |
| Shadow map | 1024 | 1024 | 2048 | two of 2048 |
| Shadows of trees and bushes | from their simplest model | from their simplest model | full | full |
| Texture sides | a quarter | half | full | full |

Trees, bushes, rocks and buildings are never left out: units hide behind them and stop at them. Texture size (`RendererOptions::halve_maps`) is settled when the game starts, so changing it takes a restart; everything else follows the setting at once. High eased off by the governor draws what Balanced does, and Ultra past its last step what High does. Both the governor and the automatic resolution go by the time any of the frame's passes was at work on the GPU, never by the passes added up, which overlap on Apple's GPUs ([perf log](perf-log.md)); the log says when the governor changes what is off.

Time for one frame, ms, of the software renderer (lavapipe, 1280x760, 13 frames, one run each, about 10% noise; read them against each other, they are not a Mac's), and the GPU memory with five packs loaded:

| Scene | Battery | Balanced | High | Ultra |
|---|---|---|---|---|
| Ember base, close | 625 | 757 | 992 | 1,294 |
| Ember base | 513 | 740 | 802 | 1,159 |
| Ember base, far | 454 | 639 | 739 | 1,208 |
| Ember base, night and rain | 520 | 790 | 926 | 1,230 |
| Battle by a wood | 1,133 | 1,494 | 3,012 | 4,752 |
| Woods in rain | 1,194 | 1,433 | 3,147 | 5,317 |
| GPU memory, most of the six | 373 MB | 454 MB | 787 MB | 826 MB |

On a MacBook with an M4 (2560x1520, `classic-wild`, governor and vsync off, whole frames timed over 300, with the Ember, wild, siege and common packs loaded, not every faction's):

| Scene, ms a frame | Battery | Balanced | High | Ultra |
|---|---|---|---|---|
| Ember base | 9.7 | 11.1 | 13.3 | 17.8 |
| Battle | 9.1 | 10.6 | 12.8 | 19.0 |
| GPU memory | 724 MB | 933 MB | 1,757 MB | 1,833 MB |

A bank of Gut Fog that fills the view adds about 1.3 ms on Balanced and 2.1 ms on Ultra there (`land-mixed`; the fog of war was lifted only in the view with the bank, so part of that is not the fog's). The edge of a wood with tall crops and four regiments by a river is the dearest view timed: 28 to 30 ms on Ultra and 17 ms on Balanced (one run each), about the same with the river open or frozen. A dam with a low river below it is 19 to 20 ms on Ultra.

The ground's and the scenery's shaders have the tier written in (`rock::at_tier`), so the tiers do not share pipelines: another tier's are made the first time it is drawn, a hitch, and the last one's are kept. On Ultra with the governor on, High's are made at the start of play on a thread of their own (`Renderer::make_ready_for`), so its first step down is no hitch either.

What each dial saves, from Ultra on the Ember base, one at a time to Battery's value: the drawn size 22%, the extras 16%, the figures' detail 11%, the plants 7% and the blades 3% (both inside the noise there); texture size saves memory, not time. Tried and not kept, because they saved nothing past the noise: one shadow tap in place of eight, no cloud shadows, one ground layer in place of three (5%).

A wood is the dearest thing in view, and most of that is its shadow. On Battery and Balanced leafy plants cast the shadow of their coarsest level. Tried at every setting, it took 29% off the battle by a wood on Ultra and 20% on High, but on an M4 the trees looked flat, because their leaves shade each other less, so High and Ultra keep the finer casters.

Each of the sun's maps is given only the scenery that can touch it, the nearest to the sun first, so that leaves hidden behind others are not cut out (`SceneryGpu::cast`, `scenery.rs`). This does not change a dot of the maps. From a hero's eye, which sees three times the trees the camera over the map does, two more things save work, and only there: a leaf's holes are read from its map once instead of up to eight times (`fs_plant_shadow_quick`), and leafy plants past 60 tiles cast the shadow of their coarsest level into the far map. Software renderer, ms a frame before and after, one run each:

| Scene | Far shadow map | Near shadow map | Whole frame |
|---|---|---|---|
| Hero in the open facing a wood, Ultra | 4,886 to 1,778 | 510 to 277 | 7,051 to 4,223 |
| Hero at the edge of a wood, Ultra | 2,787 to 1,067 | 3,455 to 1,929 | 8,476 to 5,418 |
| The same two on High | 5,046 to 1,652, and 2,720 to 912 | none | 6,487 to 2,907, and 4,509 to 2,521 |
| Over the map, battle by a wood, Ultra | 2,242 to 1,673 | 2,947 to 2,401 | 7,368 to 6,026 |

Reading a leaf's map is most of the pass there, because the software renderer unpacks the texture by hand; a graphics chip does that for nearly nothing, so expect a smaller gain on one. Choosing the casters takes 0.5 to 1.9 ms of the processor on the same busy cloud machine. Tried and not kept: leaving plants under 1.6 tiles out of the far map (nothing saved). Not tried: drawing the far map every second or third frame, whose cost would come back as a longer frame each time.

With every pack loaded the models' textures are about 1.6 GB and their vertices 0.6 GB: some 2.4 GB on the GPU on High and Ultra, by that count. A match no longer holds them all, only the families it has a use for; the GPU memory in the tables above is from before that.

### Simulation tick (low tier, 6 players, late game)
| System | Budget |
|---|---|
| Commands, economy, production | 0.2 ms |
| Pathfinding (budgeted per tick) | 0.4 ms |
| Movement, formations, collisions | 0.5 ms |
| Combat and morale | 0.5 ms |
| Vision and fog | 0.2 ms |
| Everything else, hashing | 0.2 ms |
| **Total p99** | **≤ 2.0 ms** |

World-party rules (creep camps, hamlet garrisons, the relations ledger) sit in "everything else" and cost well under 0.01 ms.

**Dams (stage 8b):** the dam state is a few hundred bytes, allocated only on river maps with fords (nothing on the others). Each second the dam work is O(dams + their tiles); the front work per tick is as before.

### AI thread (host only)
AI players think outside the tick (planned on their own thread; today on the main thread between turns), so they have their own budget ([18 · AI](18-ai.md#performance-and-memory)):

| Work | Budget |
|---|---|
| Each AI player | ≤ 2 ms average per 50 ms tick |
| Rehearsal (top difficulty), all AIs together | ≤ 15 ms average per tick; spikes allowed, the sim never waits |
| Each mercenary company or faction mind | ≤ 0.2 ms average per tick |

**Measured (AI-1 step 1, 2026-10-12):** two General-level battle AIs fighting each other on the generated map cost about 0.003 ms per tick between them on average and 0.11 ms in the worst tick (release build, Linux CI-class machine; the ignored `watch` test in `gc_match/src/battle.rs` prints it). That is so far under budget that they still run on the main thread just before each tick; they move to their own thread when rehearsal (AI-2) makes thinking expensive. Their memory is tracked under the `ai` tag in the dev overlay. **AI-1 step 2 (2026-10-13):** reading the ground raises the worst tick to 1 to 2 ms, the tick in which one AI weighs where its line should stand (every 3 s, each AI on its own beat); the average stays under 0.01 ms. **AI-2 (2026-10-15):** a Warlord costs the main thread about 0.03 ms a tick on average and 5 to 9 ms at worst; its rehearsals run on worker threads, about 28 ms of the other cores' time per tick on a 4-core machine (over the 15 ms rehearsal budget), and a live game never waits for them ([18 · AI](18-ai.md#rehearsal-thinking-ahead-with-the-real-simulation)).

## The big ideas that make the numbers possible

Collected here so they're easy to find; detailed in [10 · Architecture](10-architecture.md).

1. **Regiments in the sim, soldiers in presentation.** The deterministic state is hundreds of formations, not thousands of soldiers. Simulation memory and CPU scale with regiments.
2. **Lockstep networking.** Bandwidth and replays scale with clicks, not units.
3. **Small shared textures.** Stand-in units and buildings are palette-coloured; textured soldiers share one 512 × 512 texture array, BC7-compressed to about 1 MB per material (4 MB as RGBA8).
4. **Bone animation textures with four-bone skinning.** Kilobytes per unit type instead of megabytes.
5. **One instanced draw per model and level of detail**, 64 bytes per soldier (`SoldierInstance`; 16 bytes was the target). Most soldiers' two farthest levels are small meshes painted in their vertices, with no texture reads ([10](10-architecture.md), level of detail).
6. **Commander View.** Zooming out makes rendering *cheaper*. The terrain follows the same rule: each 32 × 32-tile chunk is drawn at one of four levels of detail by its distance from the eye (8,192, 2,048, 512 or 128 triangles), so the cost of the ground stops growing with the map's size once most of it is far away. The sun's shadow pass draws the same levels. `RenderStats` has the terrain triangles of both passes and the chunk count at each level.
7. **Target: baked terrain lighting** for the fixed per-map sun, so only dynamic objects cast real-time shadows. Today the terrain also casts into the shadow map in real time; baking waits on a profile showing the shadow pass costs too much.
8. **Zero-copy, GPU-ready asset packs,** embedded in the executable (the art by the assembler, `gc_art`) and read in place.
9. **Fixed pools, zero allocations per tick**, verified by test.
10. **Incremental fog of war.** The first step is built (vision timers per party, for regiments in cover); sight ranges and the explored layer were built with Conquest fog of war (step 5b, 2026-10-17).
11. **Target: shared flow fields** for armies heading the same way. Pathing uses waypoint routes for now.
12. **Compressed-in-memory audio** (ADPCM decoded during mixing; music is looped from the embedded bank today, streaming is a target).

## Hill-climbing process

Performance work is continuous, measured and recorded.

### Instruments
- **Dev overlay (`` ` `` or `F11`):** frame time, sim tick time, memory per tag, GPU memory, draw calls, instance counts. Network RTT, jitter and delay are a target.
- **GPU timings (2026-11-26):** `--gpu-times` (with `--frames N`) prints each pass's average GPU time at exit, from frame 20 on; the dev overlay shows the same live with the world's resolution. Timestamp queries round each pass (skin, shadow, world, glow, screen) and, where the GPU can write them inside a pass (Vulkan and Direct 3D 12, not Metal), splits of the world pass (scenery, soldiers, terrain, boxes and sky, particles). Read a few frames late from a ring of four buffers, so the game never waits for them (`gc_render/src/timing.rs`). On lavapipe the splits inside a pass mislead (it bins a whole pass before it draws it); trust only whole passes there. Two dev knobs make runs comparable: `GC_PLAY_FROM=S` plays a live match's first S seconds as fast as it can, then turns on the director camera (with `GC_HOLD_CAMERA=1` the camera stays where it is, to time a still view of a busy match); `GC_STILL_AT=N` holds frame N on screen for 8 s (for a screenshot) and runs the picture's clock by frames, so two runs draw the same frame.
- **Tracy** profiling in instrumented builds.
- **Tagged allocator** for exact memory attribution on the CPU side. GPU memory is a sum the renderer keeps by hand (see the memory budget above); a real GPU allocation wrapper is a target for the renderer's next pass.
- **Allocation-in-tick tripwire:** a test and the `gc_bench` gate fail if the sim allocates during a tick.

### Benchmark suite (`gc_bench`)
Target suite, replayed headless (sim) and rendered with a scripted camera (frame). Only `drill`, `pathing-storm`, the headless half of `field-8000pt-2v2` and `conquest-6p` exist so far:

| Scenario | What it stresses |
|---|---|
| `warfield-6p-60min` | Recorded 6-player match: peak memory, p99 tick, replay size |
| `field-8000pt-2v2` | Grand Battle with ~6,000 soldiers in contact: frame time, puppets, combat |
| `pathing-storm` | 120 regiments ordered across the map at once: pathfinding budget |
| `big-storm` | 360 regiments (6 players x 60) ordered across the 768-tile ridged map in the same tick: pathfinding budget on big maps |
| `siege-and-fire` | Many structures, artillery, particles: GPU effects |
| `zoom-sweep` | Camera from closest to Commander View: LOD transitions |
| `cold-start` | Launch to menu, menu to match |

**Built so far:** four scenarios, gating tick p99 (target ≤ 2 ms, fails over 2.5 ms), sim heap (≤ 8 MB) and allocations per tick (0), plus an instruction-count baseline (below); `conquest-6p` has big-map budgets of its own. CI runs all four on every pull request (on macOS only after the merge, since 2026-12-26); on the macOS and Windows runners, whose clocks are too noisy to gate on, a p99 over budget only warns (a slowdown only those machines show would therefore be caught on players' machines rather than by CI). The first two run on a 256-tile ridged test map (`gc_sim::scenario::ribs_map`; `--open` runs them on an open plane instead).
- `drill`: four scripted players with 300 regiments each, ordering moves and group moves and fighting, for 12,000 ticks. With pathfinding (M1 step 6) it measured about 0.75 to 0.9 ms p99 (0.5 ms on the open plane); since friends push through each other slowly and fall into disorder (2026-10-15) it runs about 1.35 times slower a tick (about 0.75 ms p99 on CI's Linux runner, 1.4 ms in the noisier cloud build container); the M1 performance pass took about 12% back (about 1.2 ms in the cloud container, see [the performance log](perf-log.md)), with 2.7 MB of sim heap (the nav grid and portal graph are most of it) and 0 allocations, in the cloud build container. Routes that keep the whole block clear of the banks, and blocks that queue and narrow into columns in fords (2026-10-17), made a drill tick about 1.3 to 1.4 times dearer again (about 1.75 to 1.95 ms p99 in the cloud container, 3.7 MB of sim heap, still 0 allocations; see [the performance log](perf-log.md)). Checking for friends in the way at most every other tick, and a cheaper scan for them, took about 13% back off the slowest ticks (about 1.45 to 1.5 ms p99 in the cloud container; see [the performance log](perf-log.md)). CI's macOS runner is the noisiest: it has timed the same code anywhere from 1.2 to 2.8 ms p99, against 0.95 to 1.5 ms on Linux. So on macOS the p99 budget only warns (`gc_bench --warn-on-time`, decided with Mario 2026-10-17); Linux and Windows still failed on it, as the best of three runs since 2026-12-03 (`scripts/bench-retry.sh`; Mario chose it over a looser budget after the drill p99 failed at 2,062 to 2,139 us against 2,000 on three pull requests and one run of main, none touching anything `gc_bench` uses, and passed on a re-run: a real slowdown fails all three runs, the heap, allocation and route-wait budgets do not depend on the machine and fail all three, and a run that needed a second try leaves a warning on the CI run). Since 2026-12-21 Windows only warns too: a release was held back by three runs just over budget with every hash right, so Linux alone gates the p99, with the instruction counts. Since 2026-12-26 a time fails only when more than a quarter over its budget (2.5 ms for the 2 ms p99), and anything between warns: the runners come in faster and slower machines (the same drill from 1.26 to 2.09 ms), and three tries on a slow one all missed by 4%. Routes priced by pace and blocks keeping their spacing (2026-10-30) made a drill tick dearer again: about 2.2 to 2.7 ms p99 in the cloud container against main's 1.8 to 2.0 (the spacing look first doubled it; looking every 4th tick over a finer centre hash brought most of that back), so roughly 1.2 to 1.5 ms on CI's Linux runner. The instruction baseline went up with it, against main (drill +13%, pathing-storm +10%, field +29%): plain A\* and cost-aware smoothing on priced ground, the spacing look, and the battles playing out differently (armies now reach the fight together: in `field-8000pt-2v2` up to 2,700 soldiers are in melee at once, against 2,170 on main). Sim heap went up about 0.02 MB (the spacing hash and five small per-regiment fields, kept small: a byte a coordinate for a hash cell, a flag for whether a block stepped, the step aside in 16 bits); `field-8000pt-2v2` is at 8,388,564 of its 8,388,608 bytes, after the route smoothing stopped keeping a 128 KB table of chain costs and prices each step as it reaches it, the spacing hash's chains took 16-bit regiment indexes (so `Capacities::MAX_REGIMENTS` is now 65,535), and, with veteran ranks (#354) in, the look-again countdown and the stepped and crowded flags share a byte: 8,388,564 bytes. The budget has almost no room left: the next feature that needs sim memory will have to free some first. Trailing queues, narrowing ahead of a narrows and route sharing (2026-11-01) cost about 2 to 2.5% more instructions (drill +2.5%, pathing-storm +1.9%, field +2.0%).
- `pathing-storm`: 120 regiments ordered across the map in the same tick. It also gates how long the last one waits for its route (≤ 40 ticks, 2 s); today own routes about 29 ticks, the last regiment sets off after 5 ticks (19 and 4 before the smaller search budget of 2026-11-30, 25 before the 2026-10-24 pathfinding overhaul), at about 0.45 to 0.65 ms p99 (routes that keep a berth from the banks search more of the ground).
- `--bodies` (2026-11-29, with any scenario, not gated): moves the men of every regiment near a fight as bodies beside the simulation, without changing it, and prints what they cost (stage 0 of option C, every soldier a body; see [28](28-soldier-combat.md#build-stages) and [the performance log](perf-log.md)). `GC_BODIES_ALL=1` makes every man a body all the time.
- `big-storm` (2026-11-01, run only when asked with `cargo run --release -p gc_bench -- --scenario big-storm`): 360 regiments (6 players x 60) ordered across the 768-tile ridged map in the same tick, held to the big-map budgets, with an 80-tick wait budget for the last regiment's own route. It prints "route wait" (own route) and "standing" (until the last regiment set off): before this change own routes 101 ticks and standing 101 ticks; now own routes 54 ticks and standing 11 ticks. Route sharing lends a found route to nearby searches with the same target on the same side so they walk it at once, and big maps (512 tiles across and more) get twice the search work a tick (64,000 against 32,000; since 2026-11-30 a 256-tile map gets 20,000, about the 0.4 ms pathfinding budget, and a map between 256 and 512 tiles as much more as it is wider, see [the performance log](perf-log.md)).

- `field-8000pt-2v2` (headless half): the recorded battle `replays/field-8000pt-2v2.gcr` played back. Four armies of about 1,500 soldiers (276 regiments, 6,052 soldiers; points arrive with the army builder, so "8,000 points" means 1,500 soldiers for now) on a generated 384-tile map with hills and rivers, every regiment ordered to attack the nearest enemy each second. Up to about 2,000 soldiers are in melee at once and half the field falls in the first minute. Its figures move with each change, so the latest are in [the performance log](perf-log.md): on 2026-11-29, in the cloud container, a tick took 0.27 ms at p50 and 0.60 ms at p99, with 7.09 MB of sim heap. The heap grew to fill the 8 MB budget by 2026-10-30; holding the walking grid's area numbers in 16 bits brought it to 6.86 MB (2026-10-31, see [the performance log](perf-log.md)), and holding the grid's cells in shared runs to 6.31 MB (2026-11-20). The frame half (puppets and rendering of the same battle) needs a real GPU and the game to show a 384-tile map (it plays replays since M2 step 6a, on its own 256-tile map), so it is measured on Mario's machines later. The CPU side of that half is timed headless (see "Presentation" below).

- `conquest-6p` (2026-10-17, Conquest step 6, run only when named): six players in a Conquest match played in fog of war on a 768-tile ridged map, 100 regiments each drilling about the map and 40 buildings each ordered one a tick round their corners (about 230 of the 240 go up; the rest fall on ridges or regiments), for 6,000 ticks; `--no-fog` plays it without fog. **Big-map budgets (step 6b):** a 768-tile walking grid alone is over the 8 MB heap budget, so this scenario has its own: tick p99 ≤ 5 ms and 0 allocations over the ticks no building goes up in, sim heap ≤ 48 MB, and every tick a building goes up in ≤ 40 ms (those may allocate, as the walking grid changes). The 40 ms is wall-clock, so like the p99 it only warns under `--warn-on-time`, or up to a quarter over without it (CI's macOS runner, where one scheduling spike timed a laying tick at 54 ms; [#170](https://github.com/mariothapliyal/grubcraft/issues/170)). In the cloud container it measures about 2.7 to 3.7 ms p99, 22.4 MB, and 9 ms typical and 18 ms worst to lay a building. CI runs it as a step of its own on every platform. Numbers in the [perf log](perf-log.md). Gates (fortifications stage 2, 2026-10-24) give each side with a gate that stops others a walking grid of its own (see [26](26-fortifications.md#gates)). Until 2026-11-20 each was a whole copy, about 20 MB more for each walled side on a 768-tile map; since then the grids share their cells in runs of 4,096 and keep apart only the runs round each side's own gates, so a walled side costs well under a megabyte (see "Match speed" below). A gate opening or shutting settles the walking areas by racing floods out from the gate rather than numbering the whole map, and a sector that changes alike on several sides' grids is linked once for all of them. `conquest-6p` puts up no gates, so its numbers are unchanged; a snapshot needn't carry the copies, as they are rebuilt from the gates. The per-cell door counts are made when the first gate opens, so a map without gates carries nothing extra.

**Conquest soak (step 6b, 2026-10-17):** `cargo test --release -p gc_game conquest_soak -- --ignored --nocapture` plays an hour of game time on a Large (640-tile) Classic: Mixed Conquest map (768 before 2026-10-30, when the lobby sizes came in; Large is now the biggest lobby size), set up as the lobby sets up Conquest, between six scripted sides (the Clans, the Concord and the Choir twice each; the Brood's larvae aren't built yet). Each gathers with up to 14 workers, keeps laying houses and up to three barracks, trains soldiers, upgrades its main building from minute 10 and from minute 8 sends a wave every four minutes at the next side still in, in fog of war with Annihilation on, so bases fall and sides go out. It prints each minute's tick times, regiments, buildings, sim heap, all heap and process memory, and fails if the process goes over 6 GB or the sim heap over the big-map 48 MB. CI runs it on Linux. Last run (on 768): up to about 150 regiments and 70 buildings, worst tick 30 ms (a razed base), sim heap 26 MB, process 57 MB (79 MB at its peak by the OS's count). The process is the simulation, the map and the game data with no window or GPU; the renderer's share of the 6 GB is measured in the game. `SOAK_MINUTES=N` plays a shorter one.

The other scenarios need features that don't exist yet (a recorded hour-long 6-player match, rendering benchmarks).

### What a part of the picture costs

`scripts/shader-trials.py GRUBCRAFT [the game's flags]` runs a release build some twenty times, each time with one costly thing taken out of the shaders (`GC_SHADERS=DIR`, a dev knob, reads them from a folder, with no build), and prints the median frame of each beside the plain runs around it. `--since COMMIT` puts that commit's shaders back one file at a time. Run it on the graphics chip in question; the software renderer's answers are different ones.

`--gpu-times` prints, besides the GPU's passes, the processor's side of a frame (ticks, the lists of what to draw, handing them over, waiting) and the longest frames with how much art was copied just before them. Every `--frames N` run prints the GPU's memory by label when it ends, and F11 does so at any time. `GC_ART_FRAME=MB` sets how much art a frame copies, and `GC_SHADER_CHECKS=1` puts back the counters wgpu writes into loops.

### Match speed

`cargo test --release -p gc_game match_speed -- --ignored --nocapture` plays Conquest between General AIs on a Large Wilds map (seed 2) for 2, 4 and 6 players (`MATCH_PLAYERS=2,4,6`, `MATCH_MINUTES=20` by default, `MATCH_LEVEL`), timing the simulation and the AI minds apart each tick and printing the sim and AI heaps every 10 minutes. `MATCH_LAND=river` plays on a map whose river cuts the two starts off, so the minds look for bridges, and `MATCH_LIVING=1` with weather, seasons and Titan Events. It names the ten slowest ticks of the minds and which planner of which player each went on (`gc_ai::cost`), and `MATCH_CEILING=60` fails a run in which the minds took longer than that on any tick; the six-hourly batch runs it so. Generals wall their towns and put up gates, so this is the late-game load a six-player match of Generals really carries. The `gated-towns` stress scenario ([40](40-real-play-checks.md)) plays the gate part of it in a second: six walled towns, each side's regiment marching out of its own Gate and home twice.

Sim memory and speed pass (2026-11-20), 60 minutes, cloud build container (ms a tick; MB of sim heap at its peak):

| Players | sim p99 before | after | sim max before | after | ticks over 16.7 ms before | after | sim MB before | after |
|---|---|---|---|---|---|---|---|---|
| 2 | 2.12 | 2.05 | 22.1 | 16.6 | 4 | 0 | 34.7 | 21.5 |
| 4 | 8.83 | 4.34 | 70.6 | 15.6 | 367 | 0 | 60.5 | 24.9 |
| 6 | 38.87 | 6.48 | 85.4 | 16.6 | 885 | 0 | 73.4 | 26.5 |

Before, the six-player match was over the big-map 48 MB heap budget and spent 885 ticks over a frame's 16.7 ms; the sim heap now grows by about 1.2 MB for each side after the first two, where it grew by about 10 MB. The AI minds were unchanged by that pass.

**Computer players** (2026-12-22, wave 1a of [50](50-next-level.md)): the minds' worst tick was a whole-map search. 20 minutes, cloud build container (ms a tick; the living world is the same match with weather, seasons and Titan Events):

| Match | minds p99 before | after | minds max before | after | ticks over 16.7 ms before | after |
|---|---|---|---|---|---|---|
| Still weather | 0.80 | 0.50 | 623 | 9.8 | 12 | 0 |
| Living world | not measured | 0.50 | not measured | 9.6 | not measured | 0 |
| Two Generals cut off by a river | not measured | 0.15 | not measured | 4.8 | not measured | 0 |

What is left at the top is laying out a town wall (about 9 ms, the ring) and the look for thicket (about 4 ms). The simulation's own worst ticks in the living world were rivers that flood or thaw, up to 50 ms with two players and 136 with six; they take 23 and 34 since 26 December 2026 ([perf log](perf-log.md)), and `match_speed` names the slowest ones. What is left in them is the links of the sectors along the river, some 14 ms on the first grid.

### Presentation

`cargo test --release -p gc_game presentation_bench -- --ignored --nocapture` times the CPU half of the picture in the grand battle, with no window or GPU: `field-8000pt-2v2` is played on from tick 600 for 300 ticks, three frames a tick, and each frame advances the puppets and builds the draw lists of the living and the dead as the game does, the camera held over the thickest of the fight. Scenery, buildings and effects are not in it, the ground is flat, and nothing is fogged. It then puts the draw lists through the skinning budget without a GPU (`gc_render::budget_meter`) and prints the frame that asked for the most vertices.

Cloud build container, 2026-12-21, before and after figures off screen were posed only for a shadow that reaches the view, the dead gave way first over budget and men nobody can see stopped being animated (before: commit 55b7732 with the same scene, its budget rule copied into the benchmark):

| Camera distance | ms a frame, mean (p99) | figures asked | vertices asked | vertices posed | figures left out |
|---|---|---|---|---|---|
| 30 | 1.33 (1.86) → 0.74 (1.32) | 2,204 → 1,390 | 8.83M → 4.99M | 4.15M → 3.96M | 0 → 0 |
| 60 | 1.33 (1.93) → 0.80 (1.50) | 2,712 → 2,443 | 9.35M → 6.91M | 4.19M → 4.18M | 16 → 0 |
| 110 | 1.39 (2.13) → 0.88 (1.53) | 3,677 → 2,694 | 7.74M → 4.49M | 4.19M → 3.91M | 1,273 → 0 |
| 200 | 1.48 (2.20) → 0.84 (1.34) | 5,589 → 3,155 | 10.40M → 4.73M | 4.19M → 4.19M | 2,710 → 293 |

With the new models, 2026-12-27, the same container (`GRUBCRAFT_ART` set to the art files):

| Camera distance | ms a frame, mean (p99) | figures asked | vertices asked | vertices posed | figures left out |
|---|---|---|---|---|---|
| 30 | 0.43 (0.60) | 835 | 6.73M | 3.68M | 0 |
| 60 | 0.45 (0.64) | 1,015 | 4.63M | 4.18M | 0 |
| 110 | 0.57 (0.75) | 1,115 | 1.49M | 1.49M | 0 |
| 200 | 0.70 (0.88) | 1,500 | 0.88M | 0.88M | 0 |

### GPU work

Asked 2026-11-26: halve the GPU's work for integrated graphics without a visible loss. Measured in a six-player General battle (seed 3) 200 s in, with `--gpu-times`, `GC_PLAY_FROM=200` and `GC_STILL_AT`, on lavapipe in the cloud container (a software GPU: its vertex work is costly and its MSAA about three times dearer than a real GPU's, so pixel savings show smaller on it than they will on a real one):

| Change | GPU time a frame | Picture |
|---|---|---|
| Frame cap and V-sync now honoured | half on a 120 Hz screen at the default 60 cap (a light scene: 111 fps uncapped, 60 capped) | the same |
| The world under the opaque bottom bar left undrawn (scissor, and culling and the sun's shadow square fitted to what shows, with 3% to spare for the shake and the blurs) | about 7% less | the same; shadows a touch finer, as the shadow square covers less ground |
| Terrain slopes worked out once at load (an `Rg16Float` texture read with the heights' filter) instead of four height reads a pixel | about 6.5% less | the same (80 dB against the old) |
| Terrain drawn after scenery and soldiers, so its pixels behind them fail the depth test before they are shaded | not measurable on lavapipe; helps immediate-mode GPUs (Intel, AMD, NVIDIA), Apple's sort it out themselves | the same |
| All of the above, 1280x760, no MSAA, three runs each | 565 ms before, 512 after (9% less) | the same |
| Balanced or Battery lowering the world's resolution (only while the GPU cannot keep up, on Balanced) | emulated Retina, 2560x1520 with MSAA: 3,159 ms full, 2,402 at 75% (24% less) | thin pike shafts a little softer; hard to see |

So a GPU that keeps up loses nothing and spends less; one that cannot gets the world drawn up to 30% smaller (half the pixels) on Balanced, and a steady frame rate, instead of stuttering. Tried and not kept: one shadow-map tap instead of the soft filter (6% less, visibly harder shadow edges), cheaper ground noise (2%, visible). Not measured yet: a real integrated GPU and Mario's Mac; the dev overlay shows the numbers on any machine.

Then on 2026-11-27, the same scene and also its first seconds, where the camera stands still (the scene above has the director camera moving all the time):

| Change | GPU time a frame | Picture |
|---|---|---|
| The sun's view of what holds still (the ground, and scenery with no vertex in the wind) kept between frames; each frame copies it and draws the trees, soldiers and boxes over it | still camera: the sun's pass 110 → 69 ms; moving camera: the same as before (it is used only once the camera has held still for a frame) | identical, pixel for pixel |
| Scenery outside the view that only casts a shadow onto it (the sun sees more than the camera) left out of the world pass, which was clipping it vertex by vertex, and drawn into the shadow map, the far ones at their coarsest level | still camera: scenery triangles in the world pass 642k → 259k; the sun's pass 69 → 45 ms | identical, pixel for pixel, at noon, golden hour and dusk |
| Both, still camera, three runs each | 467 ms on main (482, 456, 464), 391 after (394, 389, 389): 16% less; the sun's pass 105 → 46 ms | identical |
| Both, moving camera, three runs each | 530 ms on main (534, 529, 527), 516 after (520, 514, 515): 3% less | the same up to run-to-run noise |
| Fullscreen (Settings, or `Alt+Enter`; `Ctrl+Cmd+F` on a Mac) | not measurable here: the saving is the system's compositing, which lavapipe under Xvfb does not do | the same |

Measured and not built: flat cut-outs for distant trees would save at most about 1% now (drawing no tree past level 1 saved 0 to 6 ms of 386), too little for the risk to the trees' look; working out the ground height once per tree instead of once per vertex at most 2%. Coarser soldier models sooner (the tiny triangles idea) saved about 5% but thinned pike shafts on a Retina screen, held back until the coarse models are re-baked. The ground is now the biggest cost: 36% of a still-camera frame, most of it the grass and soil detail (about 20%) rather than its lighting (7%).

Then the kept ground ([10](10-architecture.md), "The kept ground"): what the ground is at each pixel is stored the frame after the camera, the land and the weather settle, and read back after, so only its lighting is worked out again. Three runs each against main (after the two changes above), with and without anti-aliasing (MSAA, the default, is about three times dearer on lavapipe than on a real GPU, which hides pixel savings):

| | main | kept ground | Picture |
|---|---|---|---|
| Still camera, battle start, anti-aliasing on | 965 ms (944, 977, 978, 961) | 804 (802, 791, 818): 17% less | 0.6% of pixels a step or two of 255 apart (at most 5), on the edges between the ground's triangles |
| Still camera, battle start, anti-aliasing off | 380 ms (375, 383, 382, 379) | 284 (286, 283, 283): 25% less | 0.1% of pixels, at most 3 steps |
| Still camera 200 s in, regiments marching and fighting, anti-aliasing off (`GC_HOLD_CAMERA`; against `--no-kept-ground`, which draws main's picture) | 381 ms (382, 384, 376) | 284 (282, 287): 25% less | 0.1% of pixels, at most 3 steps |
| Moving camera, anti-aliasing off, 100 frames (first version) | 588 ms (565, 571, 609, 606) | 604 (593, 595, 612, 615) | the same |
| Rain and snow (one still run each) | | the same as main, pixel for pixel, while the rain soaks in; kept again once it has | |

A moving camera never stores the ground and draws it with the same shader and draw calls as main. Its runs averaged 1 to 3% higher in each of three sets, inside main's own spread between runs (up to 8%), but always that way round, so it is the first thing to check on a real GPU. The moving runs were made before the clean-up that stores the drawn height and shares the keep rule with the shadow map; a moving frame's path did not change in it. 32 bytes a pixel of the world's image: 31 MB at 1280x760, 131 MB for a 2560x1600 world.

### Gates in CI
- Every pull request runs the headless benchmarks on CI machines and compares them against a stored baseline: **> 5% regression in any tracked metric fails**, unless the PR updates the baseline with a written reason (PRF-7). The tracked metric is the number of instructions each scenario executes under valgrind's callgrind (`scripts/bench-gate.py`, on the Linux runner, against `tools/gc_bench/baseline.json`). Instruction counts do not move with how busy a shared machine is: repeat runs agree to better than 0.001%, where wall-clock times on a CI runner vary far more than 5%. The fixed budgets above (p99 tick, heap, allocations) stay as an outer net. The scenarios are smaller than the timing runs so each takes about half a minute under callgrind: `drill` with 150 regiments a player for 1,200 ticks, `pathing-storm`, and the whole `field-8000pt-2v2` replay. A PR that changes how much work the simulation does on purpose runs `scripts/bench-gate.py bless` in the same PR and says why; the gate prints a note when a PR is more than 5% faster, so the gain can be locked in the same way. The counts also go up as the `bench-instructions` artifact of each run. *(Not covered here: the computer players' cost, which the six-hourly batch holds to a ceiling with `match_speed`. `gc_bench` does not depend on `gc_ai`, and the Warlord's rehearsals are known to run over their budget, see [18 · AI](18-ai.md).)*
- The simulation heap (8 MB) is gated in `gc_bench`. Per-tag memory is reported but not gated. `scripts/smoke-run.py` fails the build if the game's process memory peaks over 6 GB during its 300-frame battle, on Linux with a software GPU, on the Mac app and on the Windows build's zip. It then plays 600 more frames as if the window were hidden (`--hidden-frames`) and fails if the last 300 of them grow the process by more than 32 MB (each reading first waits for the GPU to finish what it was sent: Windows' software GPU runs far behind the game, and its queued work showed as hundreds of MB that are not kept) or if they go by without pausing. The Linux smoke run is pinned to Ubuntu 24.04: on 26.04's Mesa 26 lavapipe a battle frame took about 12 s instead of 1. That is a short battle; the hour-long six-player match in the headline table is the Conquest soak above (simulation, map and data, without the renderer), which CI runs on Linux.
- Frame benchmarks are a target: `gc_bench` has none yet. They will run on real reference hardware (Mario's machines), since CI machines have no representative GPU.

### The loop
1. Each milestone ends with a **performance pass**: profile the benchmark suite, list the top three costs.
2. Optimise them, measure, and record before/after numbers in [the performance log](perf-log.md) (started with the M1 pass on 2026-10-15).
3. Tighten budgets when there is headroom. Budgets only ever go down.

### Optimisation backlog (ideas to try when the numbers ask for it)
- Move soldier puppets to a GPU compute pass.
- GPU-driven culling and indirect draws for structures and soldiers.
- Half-resolution particles and fog composited at full resolution.
- Variable-rate simulation for far-away or idle regiments (sim-safe only if deterministic).
- Delta-compressed snapshots against the previous keyframe for faster rejoin.
- Built: the multisampled colour and depth are transient, so on tile-based GPUs (Apple) 4× MSAA costs no memory.
- Texture streaming by mip level for the terrain material array on the largest maps.
