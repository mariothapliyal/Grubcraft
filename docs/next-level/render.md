# Findings: the renderer (`render`)

Read at commit 4827c14. Nothing was built or run. Times marked "docs" are the repo's own, measured
on a software renderer (lavapipe). Anything marked "my arithmetic" is worked out from the code and
from the model packs (scanned with throwaway scripts), not measured on a GPU. Paths are
under `crates/gc_render/src` unless given; `main.rs` means `crates/gc_game/src/main.rs`.

## Top 5

1. **RENDER-1. The renderer poses and draws whole armies the camera cannot see.** Every soldier in
   the sun's shadow square counts as visible: at golden hour (the default light) that is 6 to 8
   times the ground on screen. Those behind the camera are drawn at the finest level. A small fix,
   the same picture, and close and middle views of a battle ask for 2 to 4 times fewer vertices.
2. **RENDER-2. Big battles silently lose soldiers, walls and buildings.** The vertex budget holds
   about 2,300 figures at the coarsest level. A Grand Battle has 6,000. The rest are left out, from
   the back of the list: buildings and walls first, then the last faction's troops.
3. **RENDER-3. Far soldiers cost 1,800 to 2,400 vertices for a figure 16 to 40 pixels tall.** Re-bake
   the two coarse levels as small welded meshes: 10 to 20 times less work, room for 16,000 or more
   figures, and pikes that stay thick.
4. **RENDER-4. Work the ground out in map space, not again for each pixel of each frame.** The
   ground is the biggest cost (36% of a frame, docs), and today's saving stops when the camera
   moves. It is also the best visual leap: Ultra ground, paths, scorch and skirts on every tier.
5. **RENDER-5. The dead and the buildings are re-posed and re-skinned every frame** though they
   never move. Give them a static path and let them into the kept shadow map.

RENDER-1 and RENDER-2 are urgent. They are small, and together they fix most of what a player
would notice in a big battle.

---

### RENDER-1 · Soldiers only the sun's square can see are posed and drawn, at level 0 behind the camera

- **Kind:** performance (and a quality bug, because it eats the budget of those on screen)
- **Payoff:** huge. It decides how much work every battle frame does, on every tier.
- **Effort:** S to M. **Risk:** low. Sim behaviour: no change.
- **Confidence:** CONFIRMED for the code. The ratios are my arithmetic.
- **Evidence:**
  - `LodView::place` (`main.rs:1754`) keeps a figure when `Cull::sees` is true. `sees`
    (`lib.rs:410`) is "in the camera's planes **or** in the sun's planes", and `Renderer::cull`
    (`lib.rs:2065`) hands it the matrix of the whole 2048 shadow map.
  - That square is a bounding square round the visible ground, stretched along the ground by a low
    sun. Copying `sun_view_proj` and the camera's numbers, on flat ground:

    | Zoom | Ground on screen | Kept now, noon | Kept now, golden hour | Kept now, dusk | Truly able to cast into view |
    |---|---|---|---|---|---|
    | 30 | 2,263 tiles² | x3.9 | x8.2 | x17 | x1.2 to 1.4 |
    | 60 | 5,374 | x3.1 | x6.6 | x13 | x1.1 to 1.2 |
    | 110 (default) | 12,124 | x2.7 | x7.2 | x8.2 | x1.04 to 1.13 |

  - `lod_for` (`main.rs:1702`) uses `depth.max(1.0)`, so a figure beside or behind the eye measures
    as huge and gets **level 0**: 7,600 vertices on average, although the shadow pass never draws
    finer than level 2 (`SHADOW_MIN_LOD`, `soldiers.rs:21`).
  - `SoldiersGpu::draw` (`soldiers.rs:1214`) skips only ghosts, so these figures also go through
    the world pass and are clipped there vertex by vertex.
  - For 6,052 soldiers spread over 130 x 70 tiles at golden hour (my arithmetic, mean vertices a
    level; "asked" is before the budget cuts in):

    | Zoom | On screen | Posed now | Needed | Vertices asked now | Needed |
    |---|---|---|---|---|---|
    | 30 | 1,440 | 4,370 (1,238 of them off screen at level 0) | 1,483 | 23.4 M | 6.5 M |
    | 45 | 2,085 | 4,867 | 2,133 | 19.5 M | 7.4 M |
    | 80 | 3,858 | 5,678 | 3,936 | 13.6 M | 9.4 M |

    The budget is 4.2 M. So today the unseen push the seen to coarser levels and then off the
    list. A third of that army (2,000 men, zoom 45) asks 6.4 M and needs 2.4 M: with the fix it
    fits at full quality.
  - The same mistake was found and fixed for scenery (docs/12, "Scenery outside the view that only
    casts a shadow"): 60% fewer scenery triangles in the world pass, identical pixels. Soldiers
    never got it.
- **Change:**
  1. In `Cull`, keep the sun's direction and test the shadow's sweep: a caster counts if the
     capsule from its sphere along the light, down to the lowest ground, touches the camera's
     planes. Per plane: `max(d(p), d(p + sweep)) >= -radius`. Two dot products a plane.
     Limit the sweep's length by the lowest ground near the view, not by zero, or a low sun over a
     highland map keeps too much.
  2. Return which it was. Put sun-only figures in their own batches with `on_screen: false` (as
     `SceneryBatch` has), clamp their level to 2 or 3, and skip those batches in the world pass and
     in `draw_contacts`.
  3. Use the same test for scenery chunks (`gc_game/src/scenery.rs:992`, `1099`) and for the sun's
     terrain chunks (`lib.rs:3390`).
  4. **First give still models a real bounding radius.** `place` uses the height plus 0.75 tiles;
     47 of 494 packed models reach past that, siege ramp decks by 1.6 tiles (RENDER-14, a). The
     generous sun test hides it; a tight one would make them pop at the screen's edge.
  5. Footstep dust is made for everyone `place` keeps (`main.rs:6263`), so check dust at the
     screen's edge.
- **Verify:** pixel-compare noon, golden hour and dusk at zooms 14, 30, 60, 110 and 160, and in the
  ride view, with a dev switch for the old test. Unit test: random casters, brute-force shadow
  points against the frustum, none missed. Watch "soldiers posed" and `skin`, `shadow`, `world`.

### RENDER-2 · Over the budget, walls and buildings vanish first, then whole kinds of soldier

- **Kind:** bug
- **Payoff:** huge for Grand Battles and big sieges: missing troops look like a broken game.
- **Effort:** S for the order, the count and the test. The cure is RENDER-1 and RENDER-3.
- **Risk:** low. Sim behaviour: no change.
- **Confidence:** CONFIRMED that the code drops them and how many fit. LIKELY how often a player's
  camera reaches it; the dev overlay's "NOT DRAWN" line in a Grand Battle would settle it.
- **Evidence:**
  - `SKIN_VERTICES` is 4,194,304 (`soldiers.rs:30`). From the packs, 31 rank-and-file models average
    2,399 vertices at level 2 and 1,791 at level 3. So **about 1,750 figures fit at level 2, or
    2,340 with everyone at level 3**. Bone Pikes: 1,554. Bound Dead: 1,270. Yari: 3,228.
  - The lobby offers Grand Battle at 8,000 points (`gc_ui/src/lobby.rs:703`); the recorded 2v2 has
    6,052 soldiers, plus corpses, which use the same budget (`main.rs:9247`). At the default zoom
    of 110 such a field, with average models, needs over 10 M vertices even at level 3, so more
    than half of the figures in view are left out.
  - `prepare` (`soldiers.rs:1064-1092`) makes the finest runs coarser, wherever they are, then cuts
    whole runs **from the last batch back**. `Art::finish` (`main.rs:1789`) lays batches out in
    model order, and `gc_game/build.rs:70-113` joins `models.pak` first, then the building packs. So
    walls, siege kits and buildings are cut first, then the Brood, then the Concord.
  - The only sign is one line in the dev overlay (`main.rs:10196`). No test or CI run checks it.
  - docs/10 line 337 still says "about 6,000 soldiers and 8,192 corpses fit", which was true of
    "today's five models" with "under 300" vertices at the coarse levels.
- **Change:**
  1. In `Art::finish`, emit still models (`looks.is_still`) straight after the ghost, then the
     living, then the dead. The dead need buckets of their own, or a mark, to be cut first.
  2. Cut evenly: when a run must shrink, leave out every n-th figure across the farthest runs and
     draw them as the box corpses already fall back to, so a regiment thins and never vanishes.
  3. Make runs coarser by farthest first within a level, not by batch order.
  4. Log once a match when anything is left out. Add a headless check that builds the Grand Battle's
     draw list and asserts `dropped == 0` (needs RENDER-1 and RENDER-3 to pass).
  5. Have `gc_artbake` print and limit **vertices** a level, not only triangles.
- **Verify:** replay `field-8000pt-2v2.gcr` at zoom 110 with F11 up, before and after.

### RENDER-3 · Bake true far meshes for soldiers and buildings

*Built for the older soldiers (docs/perf-log.md) and taken out with them, December 2026: the models
in the art files bring their own coarse levels, made by hand and textured.*

- **Kind:** performance and quality
- **Payoff:** huge. It cuts posing, shadow and world vertex work together, 10 to 20 times at far
  zooms, and is what lets thousands of soldiers, their dead and their walls all be drawn.
- **Effort:** L (baker, one small pipeline, a re-bake of every pack).
- **Risk:** medium, for looks. Sim behaviour: no change. Packs change (`MODEL_SCHEMA`).
- **Confidence:** CONFIRMED for the counts. LIKELY for milliseconds; an M1 capture would confirm.
- **Evidence:**
  - At 1080p a 1.25 tile soldier is level 0 within about 21 tiles, level 1 to 54, level 2 to 134
    and level 3 beyond (`LOD_PIXELS`, `main.rs:419`; 35 degree view). Nearly every strategy view
    draws level 2.
  - Mean of the 31 rank-and-file models:

    | Level | Triangles | Vertices | Vertices a triangle |
    |---|---|---|---|
    | 0 | 6,797 | 7,636 | 1.12 |
    | 1 | 3,327 | 4,775 | 1.44 |
    | 2 | 1,340 | 2,399 | 1.79 |
    | 3 | 944 | 1,791 | 1.90 |

    A clean mesh has 0.5 to 0.7. These are high because the simplifier keeps a copy of a vertex for
    every texture and normal seam (`tools/gc_artbake/src/main.rs:1141-1206`). By position and bones
    alone, level 2 has 1,201 distinct vertices and level 3 has 924.
  - A figure 16 to 40 pixels tall covers about 100 to 250 pixels with 950 to 1,340 triangles. That
    is 4 to 9 triangles a pixel, the worst case for any GPU, and with 4x MSAA more so.
  - 6,000 soldiers, if the budget let them through: at level 2, 8.0 M triangles and 14.4 M vertices
    a pass; at level 3, 5.7 M and 10.7 M. Each vertex is posed once and fetched twice.
  - At the cap, memory traffic is about 124 bytes a vertex (skin reads 32 and writes 24, the world
    pass reads 56, the shadow pass 12), so 520 MB a frame. An M1 or Iris Xe moves 50 to 68 GB a
    second at best, so that alone is 8 to 10 ms of a 16.6 ms frame (my arithmetic).
  - docs/12 measured switching to coarse models sooner: 5% saved, "but thinned pike shafts on a
    Retina screen, held back until the coarse models are re-baked". This is that re-bake. It does
    not ask for the switch distances the owner held back.
- **Change:**
  1. In `gc_artbake`, make levels 2 and 3 a new way: weld by position, bake albedo, team mask,
     roughness, metal and glow into vertex colour, then simplify the welded mesh with silhouette
     weight. Aim: level 2 about 400 triangles and 260 vertices, level 3 about 120 and 90.
  2. Treat long thin parts (pikes, bows, banners) by name: replace each with a 3 or 4 sided prism,
     widened so it is never thinner than about a pixel at the level's far edge.
  3. Draw them with the vertex-colour pipeline (`vs_soldier`), which exists: no texture samples, no
     tangent, a third of the varyings.
  4. Same for buildings: level 3 is 2,000 to 3,400 vertices a building, 680 a wall piece.
  5. A cheap first step in the current format: re-weld with a coarse normal and texture tolerance.
     Up to 2.3 times fewer vertices, no new pipeline.
- **Verify:** `--showroom --lod 2` and `3` beside today's at true size, 1080p and Retina, pikes
  first. Then the Grand Battle replay: nothing dropped, `skin` and `shadow` times on the owner's Mac.

### RENDER-4 · Keep the ground's material in map space (a clipmap)

- **Kind:** performance and quality
- **Payoff:** huge on both counts. It makes the dearest thing on screen nearly free per pixel while
  the camera moves, and frees that time for the largest visual step on offer.
- **Effort:** L. **Risk:** medium (cliffs, sharpness close up). Sim behaviour: no change.
- **Confidence:** LIKELY. The costs below are docs figures; the design needs a prototype.
- **Evidence:**
  - Docs: the ground is 36% of a still frame, about 20% being its grass and soil detail and 7% its
    lighting. The kept ground saves 17% (25% without MSAA) for a still camera and nothing for a
    moving one, where it costs 1 to 3%. A strategy player's camera moves much of the time.
  - `ground_material` (`world.wgsl:1850`) runs up to about ten noise lookups, 2 to 8 anisotropic texture
    reads, habitat and trample reads for each pixel. All but relief and pixel size depend only on
    the place on the map.
  - The kept ground costs 32 bytes a screen pixel: 66 MB at 1080p, 131 MB at 2560 x 1600.
  - At zoom 40 to 60, 1080p shows 28 to 43 pixels a tile. Three wrap-around levels of 2048² at 32,
    16 and 8 texels a tile, 8 bytes a texel (albedo and wetness; normal, roughness, occlusion), are
    about 100 MB, or 25 MB at 1024² on Battery.
  - Panning one tile a frame refreshes about 115,000 texels over the three levels, against about
    2 M ground pixels shaded now.
  - `trample.rs` already does the hard part (wrap-around map, scroll strips, clears), and it
    is built and in use. No document proposes or rejects this one.
- **Change:**
  1. New module: levels, dirty strips, a few budgeted tile draws a frame, one coarser level always
     ready as the fallback.
  2. Split `ground_material` in two: what depends on the place (into the map), and what depends on
     the view (small-scale normal, wet sheen, snow glint). Steep cliffs keep today's path: they
     are triplanar and few.
  3. Mark tiles dirty when fog of land, seasons, trample or buildings change them.
  4. Drop the kept ground once it is as good: one mechanism fewer.
  5. Then spend it. Ultra's ground kits on Standard (cost paid once a texel), worn paths, scorch,
     building skirts, roads and river banks as decals painted into the map, all free per pixel.
- **Verify:** moving-camera `world/terrain` time against main at equal picture; flip-book at three
  zooms; memory in the dev overlay.

### RENDER-5 · Give the dead and the buildings a static path

- **Kind:** performance
- **Payoff:** big. In a late battle the dead can outnumber the living, and a city is 100 or more
  buildings and wall pieces; none of them moves.
- **Effort:** M to L. **Risk:** medium. Sim behaviour: no change.
- **Confidence:** CONFIRMED that they are re-posed each frame. LIKELY for the size of the gain.
- **Evidence:**
  - `push_corpses` (`main.rs:9207-9275`) sends every visible body each frame, pose held on its last
    frame, into the living's buckets. Each one runs `cs_pose` (about 40 bones) and `cs_skin` again.
    Up to 32,768 are kept (`MAX_CORPSES`, `main.rs:651`).
  - Buildings and wall pieces (`main.rs:11930-11950` and `11958-11980`) take the same road with one
    bone and an idle pose. A 5.6 tile hive stays at level 0 (8,431 vertices) out to about 96 tiles.
  - Being "soldiers", they are drawn into the sun's map every frame even when the camera is still,
    so the kept shadow map (`lib.rs:3650-3690`) never holds them.
  - Final death poses are a small fixed set: `Clips::death` (`gc_game/src/models.rs:586`) picks a
    matched kill's last frame or one death clip by look.
- **Change:**
  1. Cache posed meshes by (model, level, final pose), skinned once into a long-lived buffer the
     first time they are seen.
  2. Draw them instanced like scenery: a static vertex buffer and a small instance (place, facing,
     tint, sink, height on the ground).
  3. A body moves over from the skinned path when its clip ends and it has settled. A building that
     shakes, sinks or swings its gate goes back to the skinned path for that time.
  4. Let both into the still shadow map, with a version number in `StillKey`.
- **Verify:** pixel-compare settled bodies and buildings; `skin` time in a base with nobody in it
  should fall to almost nothing.

### RENDER-6 · Index the shadow meshes by position alone

- **Kind:** performance
- **Payoff:** medium. About half the vertex work of the sun's pass (twice that on Ultra, which has
  two), with the same pixels.
- **Effort:** S. **Risk:** low. Sim behaviour: no change.
- **Confidence:** CONFIRMED for the counts (my scan, 16-entry cache). LIKELY for the time.
- **Evidence:** the shadow pass reads only a position, but uses index lists full of copies that
  differ by normal or texture place (`level_vertices`, `soldiers.rs:271-322`). Pointing each index
  at the first vertex with the same position, bones and weights takes shader runs from 2,856 to
  1,358 a figure at level 2 and from 2,081 to 962 at level 3. Skinning gives such copies the very
  same place, so depth is bit-identical.
- **Change:** in `level_vertices`, always add a separate shadow index range built through a map from
  (position, bones, weights) to the first such vertex, and re-run the vertex cache order on it. The
  same for scenery's shadow draws. RENDER-3 makes this mostly moot; do this first, it is an hour.
- **Verify:** a unit test that the remapped triangles have equal positions; pixel-compare; `shadow`.

### RENDER-7 · Trim the posing passes, and turn off naga's safety code where we clamp already

- **Kind:** performance
- **Payoff:** medium. It touches every posed vertex and every texture load.
- **Effort:** S to M. **Risk:** medium for the `unsafe` part, low for the rest. Sim: no change.
- **Confidence:** CONFIRMED for the code and wgpu's behaviour. LIKELY for the gain.
- **Evidence:**
  - `cs_skin` (`world.wgsl:3816`) works out `ground_at(pos)`, 8 texel loads, for **every vertex** of
    a soldier although it depends only on the soldier. At the cap that is 33 M loads a frame.
  - It also runs `find_job` (`world.wgsl:3439`), a binary search over all jobs, for every vertex.
  - `cs_pose`'s workgroup arrays (about 4.7 KB) are zeroed for every soldier, because
    `zero_initialize_workgroup_memory` defaults to true and `soldiers.rs:813-819` takes the default.
    Each slot is written before it is read.
  - Shaders are made with `create_shader_module`, so on Metal and DX12 naga clamps every
    buffer index and texture load and adds a 64-bit counter to every loop
    (`naga/src/back/msl/writer.rs:1086`, `hlsl/writer.rs:209`; `wgpu-hal` `metal/device.rs:185`).
    `Device::create_shader_module_trusted` (wgpu 30) can switch each off. The repo never uses it.
- **Change:**
  1. Have `cs_pose` write one extra palette slot a soldier with place, facing, ground, lift, scale
     and tip; `cs_skin` reads that. (No ninth storage buffer: 8 is the portable limit.)
  2. Dispatch skinning once a job with a small uniform offset, or look the job up once a workgroup.
  3. `zero_initialize_workgroup_memory: false` for the pose pipeline.
  4. Make trusted modules in release builds only, with loop bounding off and bounds checks kept
     wherever an index comes from instance data. Tests keep the checked path.
- **Verify:** `skin` time with `--gpu-times`; pixel-compare; run once with the Metal validation layer.

### RENDER-8 · Reuse the sun's map of the land while the camera moves

- **Kind:** performance
- **Payoff:** medium to big. Docs: for a still camera the kept map took the sun's pass from 105 to
  46 ms of a 467 ms frame. A moving camera gets nothing.
- **Effort:** M. **Risk:** medium. Sim behaviour: no change.
- **Confidence:** CONFIRMED that any movement throws the map away. LIKELY for the gain.
- **Evidence:** `StillKey` (`lib.rs:4375`) holds the exact sun matrix, and `sun_view_proj`
  (`shadows.rs:34`) slides the square by single texels, so one texel of camera movement misses. But
  the square never turns, and the sun steps only 12 times a game hour, so the land's depth is the
  same picture, only shifted.
- **Change:** draw the kept map over a square with a margin (say an eighth more each side at a side
  length in steps), and redraw only when the wanted square leaves it. The live map then shares the
  kept map's matrix, so the copy still lines up. The price is texels 12 to 25% larger, or a 2560
  kept map (12.5 MB). Combine with RENDER-1's cull so the margin holds no needless casters.
- **Verify:** moving-camera `shadow` time; look for shadow edges stepping when the square moves on.

### RENDER-9 · Make pipelines in parallel, and later, so the window is not black at launch

- **Kind:** performance (launch), quality of life
- **Payoff:** big for a first launch on Windows. The target is 1 s (docs/12); the code's own note
  says 11 s through Vulkan and 65 to 113 s through DX12 on a clean machine with software drivers.
- **Effort:** M. **Risk:** low to medium. Sim behaviour: no change.
- **Confidence:** CONFIRMED for the structure. LIKELY for the time on real drivers.
- **Evidence:** `Renderer::new` makes about 26 pipelines from 7 modules one after another on the
  main thread, including High's three post pipelines on every tier (`post.rs:255`, `338-346`) and the overlay
  pipeline twice (`lib.rs:1555-1556`). The 191 KB world text is parsed again for scenery and for
  particles. `cache: None` everywhere (for instance `lib.rs:1460`, `soldiers.rs:819`, `post.rs:306`).
  The note is at `lib.rs:813-819`, "the window black all the while". `refresh_other` (`lib.rs:1759`)
  makes the other tier's set on the main thread, "a hitch of seconds".
- **Change:**
  1. Make only overlay and post first, show the menu, and build the rest on worker threads
     (`Device` is `Send + Sync`; wgpu's DX12 layer releases its lock while it compiles).
  2. Build High and Ultra sets in the background, switch when ready, keep drawing the old look.
  3. On Vulkan, use `Features::PIPELINE_CACHE` and keep the blob beside the settings. Metal and
     DX12 drivers keep their own.
  4. Make High's post pipelines only when High is chosen.
- **Verify:** time from process start to first menu frame, cold and warm; the "clean Windows" CI run.

### RENDER-10 · Cheaper ground and water terms on Standard, same look

- **Kind:** performance
- **Payoff:** medium together on the tier that matters most. Each part is small.
- **Effort:** S to M. **Risk:** low. Sim behaviour: no change.
- **Confidence:** CONFIRMED for the code; LIKELY 2 to 5% of a frame together (my estimate).
- **Evidence and change:**
  - `clouds` (`world.wgsl:522`) runs three value-noise lookups (12 hashes) for every sunlit pixel of
    everything. Draw it once a frame into a small repeating R8 texture over the map and take one
    filtered sample.
  - `water_fall_live` (`world.wgsl:235`, called at `2614`) costs 32 texel loads for every water pixel
    on **Standard**, while High reads a baked map that is made and bound on all tiers. It is zero
    except where a river drops. Set a "this map has falls" flag at `set_terrain`, or read the baked
    value first and work the live one out only where it is not zero.
  - `light_ground` (`world.wgsl:2897`) reads `river_at` (4 loads) for every dry pixel too. Ask
    whether the ground is above the map's highest water first.
  - `ground_material` works out the dirt fringe's noise even where the fringe is zero
    (`world.wgsl:1958`).
  - `air_amount` is worked out twice a ground pixel (`world.wgsl:491` or `504`, and `2657`).
  - `fs_terrain_kept` (`world.wgsl:1760`) reads the height before it knows whether it needs it.
- **Verify:** pixel-compare (the cloud map may differ by a rounding step); `world/terrain` time.

### RENDER-11 · Terrain vertices: better index order and real chunk heights

- **Kind:** performance
- **Payoff:** small to medium; more on hilly maps with a low sun.
- **Effort:** S. **Risk:** low. Sim behaviour: no change.
- **Confidence:** CONFIRMED.
- **Evidence:** `chunk_grid_indices` (`lib.rs:4313`) walks rows of 65 vertices. The cache has long
  forgotten the row above, so each vertex runs about twice, and each run reads the height texture
  several times. Every chunk's box is 0 to the map's highest point (`lib.rs:3390-3391`, and
  `chunk_level` at `4343`), so flat land beside the view on a highland map is drawn and flat land
  near the camera gets a finer level than it needs.
- **Change:** emit indices in strips 8 to 12 quads wide. Work out each chunk's lowest and highest
  point at `set_terrain` (and where `change_ground` touches it) and use them in both places. Keep
  neighbours' levels within one step, as the crack test asks.
- **Verify:** terrain crack and level tests; `shadow` and `world/terrain` time.

### RENDER-12 · Ultra's near shadow pass draws every caster for a 24 to 40 tile square

- **Kind:** performance (Ultra)
- **Payoff:** medium on Ultra. About 95% of that pass's soldiers can be outside its square.
- **Effort:** S to M. **Risk:** low. Sim behaviour: no change.
- **Confidence:** CONFIRMED.
- **Evidence:** the pass (`lib.rs:3682-3705`) culls terrain chunks to its square (`lib.rs:3563`) but draws all of
  `Part::Shadow` and all soldiers. At golden hour and the default zoom the far square is 176 tiles
  a side against 40, so (40/176)² is 5% of its area.
- **Change:** split each shadow batch into near and other when it is filled, near figures first, and
  draw only the near range in this pass. The world and far passes draw both ranges as one.
- **Verify:** pixel-compare on Ultra; the "shadow near" time.

### RENDER-13 · Ultra works out a stone's hue at every pixel, though it is one value a stone

- **Kind:** performance (Ultra)
- **Payoff:** small to medium on rocky views. **Effort:** S. **Risk:** low. Sim: no change.
- **Confidence:** CONFIRMED.
- **Evidence:** `shaders/scenery_ultra.wgsl:167` calls `ur_stone_hue(ur_land(in.at),
  height_at(in.at))`. `in.at` is where the stone stands, the same for all its pixels. It costs noise,
  a map sample, four loads and a long run of line fits.
- **Change:** work it out in the vertex shader and pass it `flat`.
- **Verify:** pixel-compare one rocky view.

### RENDER-14 · Smaller things

| | What | Kind, effort | Confidence |
|---|---|---|---|
| a | **Low, wide pieces have too small a bounding sphere.** `place` (`main.rs:1754`) uses height + 0.75; 47 of 494 packed models reach further, siege ramp decks 2.56 tiles against 0.93. The sun's wide square mostly hides it; with `--no-shadows` they can vanish at the screen's edge. Store a true reach in `Looks`. Needed before RENDER-1 | bug, S | CONFIRMED sizes, LIKELY visible |
| b | **The window's image is taken before the CPU work** (`lib.rs:3120`), so it is held while lists are culled and uploaded. Take it just before the screen pass to cut a little latency | performance, S | LIKELY |
| c | **Always the low-power GPU** (`lib.rs:913`). A laptop with two GPUs plays High and Ultra on the weak one. Offer the choice when High or Ultra is picked (the graphics plan lists it as an open question to the owner) | quality, S | CONFIRMED |
| d | **Heights as R16Unorm** where the format feature is there (Metal, Vulkan and DX12 have it): `height_at` becomes one filtered read, not four loads and a mix. Check that 8 bits of blend weight are enough for close ground; keep the exact path for level 0 | performance, M | LIKELY |
| e | **Soldiers carry about 22 floats from vertex to pixel.** Millions of vertices make Apple's tile lists very large, and memoryless targets cannot be saved and resumed if the list overflows; wgpu-hal treats a failed Metal command buffer as finished (`metal/mod.rs:1276`), so a frame would just be wrong. Pack normal and tangent, rebuild the rest | performance, M | LIKELY; a Metal capture of a Grand Battle would confirm |
| f | **Stale docs.** docs/10:337 (budget, "under 300 vertices"), docs/10:351 (impostors not needed because the smallest level is "90 to 700 triangles"; it is 540 to 2,980), docs/12:224 (memoryless MSAA listed as to do; it is built) | docs, S | CONFIRMED |

---

## The questions asked

### Every pass, its targets and what changes by tier

| Pass | Target and format | Standard | High adds | Ultra adds |
|---|---|---|---|---|
| Pose and skin | storage buffers, 48 B a bone, 24 B a vertex | all | | |
| Contact field | 512² R8 | | on change | |
| Ground marks | 1024² RGBA8 | | 8 texels a tile | 2048², 16 a tile |
| Sun shadow | 2048² Depth16, 8 PCF taps when read | all | | contact-hardening edges |
| Sun shadow near | 2048² Depth16 | | | every frame |
| Kept ground | 2 x RGBA32Uint | still camera | same | same |
| World | RG11B10 (or RGBA16F) 4x MSAA + Depth32, resolved | all | rebuilt water, relief, marks, contact | 1K ground kits, bark kits, unit detail |
| Glow | half size down to 6 levels, same format | plain filter | wider filter | light shafts are in the fog term |
| Screen | window sRGB | grade table, UI | sharper composite | |

### Soldier drawing

Skinning is compute, once a frame. Culling and level choice are per soldier on the CPU. Draws are
direct, one instanced call a (model, level). There is no occlusion culling and no depth pre-pass;
soldiers are drawn before the ground, which does most of what a pre-pass would. Counts are under
RENDER-3.

### Would a GPU-driven design help?

Not much here, and not first. Choosing and culling on the CPU is a few dot products for 6,000
figures, and a frame has about 100 draws. The cost is **how many vertices** go through, which
compute culling does not change once RENDER-1 is done. In turn:

- **Compute culling and indirect draws:** saves some CPU time and uploads, no GPU time.
  `MULTI_DRAW_INDIRECT_COUNT` does not exist on Metal.
- **Vertex pulling:** already so for what skinning writes.
- **Clusters or meshlets:** pay off on large meshes. A 1,300 triangle soldier 30 pixels tall is one
  cluster. Mesh shaders are experimental in wgpu 30, with naga output for Vulkan only.
- **Impostors for far soldiers:** a 90 vertex mesh is nearly as cheap, turns and lights properly, and
  needs no sprite sheet for each of 55 models and dozens of poses.
- **Occlusion culling:** the camera looks down; little hides anything.

So: RENDER-1, RENDER-3, RENDER-5, RENDER-6. Revisit GPU-driven work above about 20,000 figures.

### Tile-based Apple GPUs

Load, store and memoryless use are already right: MSAA colour and depth are `TRANSIENT`, cleared,
discarded and resolved in tile. Nothing stores depth it does not need except the shadow maps, which
are read. What hurts there is vertex count (tile lists), not overdraw: opaque surfaces are sorted
out by hidden surface removal. On Iris Xe, MSAA colour and depth cost 66 MB at 1080p and real
traffic, so Balanced's lower world resolution matters more there.

### GPU memory (from sizes in the code)

| Item | Size |
|---|---|
| Models and their textures | about 350 MB (docs) |
| Kept ground, 1080p / 2560 x 1600 | 66 / 131 MB |
| MSAA colour and depth, 1080p (none on Apple) | 66 MB |
| Skinned vertices | 6 to 96 MB |
| Bone palette | 3 to 48 MB |
| Shadow maps (live, kept, Ultra near) | 8 + 8 + 8 MB |
| HDR and glow, 1080p | about 11 MB |
| Ultra ground / scenery / detail packs | 35 / 20 / 10.5 MB |
| Marks, High / Ultra | 4 / 16 MB |
| Instances, boxes, particles | about 10 MB |
| Rock, ground and scenery detail | about 16 MB |

Everything is well inside 6 GB. The two to shrink are the kept ground (RENDER-4 replaces it) and the
skinned vertices (RENDER-3).

### wgpu 30 features worth having

Trusted shader modules (RENDER-7), pipeline cache on Vulkan (RENDER-9), 16-bit normalised textures
(RENDER-14 d), 16-bit floats in shaders for the pixel work of lighting (all three backends have
them; try after RENDER-10). Not worth it now: multi-draw count, mesh shaders.

### Rank by milliseconds likely saved on an integrated GPU

RENDER-3, 1, 5, 4 (moving camera), 8, 6, 7, 10, 11. For 6,000 soldiers the first three together are
most of the frame.

### Rank by visual leap for each millisecond

1. RENDER-2 with RENDER-1: every soldier and wall on screen is actually there. Costs nothing.
2. RENDER-4's second half: Ultra ground, paths, scorch and skirts on every tier, paid for by itself.
3. RENDER-3: thick pikes at distance, and room to show levels 0 and 1 to more figures up close.
4. RENDER-5: fields that keep every body, at almost no cost.
5. RENDER-8: spare shadow time, which can buy a second shadow square on Balanced for crisp soldiers.

---

## Checked and fine

- MSAA colour and depth are transient, cleared and discarded; no needless depth store.
- The 8 MB shadow copy happens only while the camera is still.
- The kept ground's tag and distance check handles slopes, near ground and moved chunks.
- Soldier pixels never `discard`; ghosts have a pipeline of their own, so early depth works.
- `prepare`'s job limit, bone budget and overlap check hold. `draw_contacts` merges runs rightly.
- The index lists are already ordered for the vertex cache; it is the copies that spoil it.
- Trample map: seam, ghost copies, scroll clears and fade stripes are right.
- Particle ring: wrap and the governor's clears are right; a full ring overwrites the oldest.
- Ultra's painted atlas is made on a worker thread.
- Contact field and ecology map are only remade on change.
- Uploads go up 32 MB at a time; hidden windows still submit.
- The day cycle moves the sun in steps, so it does not spoil the kept shadow map every frame.
- Off-screen scenery casters are already left out of the world pass.
- Post passes take derivatives only in uniform flow.
- No shader bug that changes the picture was found on Standard or High beyond those listed.
- Already measured and turned down, not proposed again: one-tap shadows, cheaper ground noise, tree
  impostors, ground height once a tree, earlier soldier levels with today's models.
