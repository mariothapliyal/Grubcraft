# Map: the renderer (`render`)

Everything that turns a frame's lists into pixels: `crates/gc_render` (Rust plus WGSL). The game
crate decides what is worth drawing and at which level of detail (`gc_game/src/art.rs`,
`gc_game/src/scenery.rs`); this crate uploads it, poses it and draws it. Nothing here feeds the
simulation, so floats, clocks and random numbers are fine. Written at commit 4827c14 from reading
only; nothing was run.

## The short version

1. `gc_game` asks `Renderer::cull(view_proj)` for a `Cull` and builds lists: `SoldierInstance` +
   `SoldierBatch`, `SceneryInstance` + `SceneryBatch`, `BoxInstance`, particles, lights, UI quads.
2. `Renderer::render(FrameParams)` uploads them, records one command encoder, submits once.
3. A compute pass poses every soldier that moves once (bones, then vertices) into storage
   buffers. The shadow pass and the world pass both read those buffers. What stands still is posed
   once and kept (see "What stands still").
4. The sun's depth map is drawn, then the world into a multisampled HDR image, then the glow
   chain, then one "screen" pass that grades the picture and draws the UI.

Buildings, walls, siege engines, birds and corpses are all "soldiers" to this crate.

## Files

| File | What it is for |
|---|---|
| `lib.rs` | `Renderer` (owner of everything), `Globals` uniform, `Cull`, `RenderOptions`, `RenderStats`, terrain chunks and their levels, render targets, the kept shadow map, the order of the passes |
| `soldiers.rs` | `SoldiersGpu` and `ModelGpu`: model upload (`level_vertices`), the per-frame plan (`prepare`), jobs, the pose and skin dispatches, soldier pipelines, contact patches, vertex and bone budgets |
| `soldiers_ultra.rs` | Ultra's 512 px detail classes, per-unit class maps, its own textured pipeline |
| `scenery.rs` | Instanced trees, rocks and grass. `Part` picks which batches a pass draws |
| `scenery_ultra.rs` | Ultra bark, leaf and stone kits, spliced into `scenery.wgsl` |
| `ground_ultra.rs` | Ultra ground and cliff texture arrays, spliced over `ground_material` |
| `shadows.rs` | Fits the sun's square to the view (`sun_view_proj`), and Ultra's near square |
| `shadow_ultra.rs` | Splices contact-hardening shadows and light shafts into the world text |
| `settle.rs` | `Settle` and `Use {None, Keep, Kept}`: when something may be kept between frames |
| `covered.rs` | What the interface's opaque parts hide: the mask of the world pass, the composite's rectangles |
| `kept_ground.rs` | The ground's material per pixel, kept while the camera is still |
| `ground_once.rs` | The ground worked out once a pixel and not once a triangle: how far off it is and how it leans, the marks in the stencil, the pass over the whole screen |
| `calm.rs` | Where fog, marks and habitat are the same for tiles around, so that the shaders leave the noise out |
| `contact.rs` | 512 x 512 field of what stands near the ground, for soft darkening (High, Ultra) |
| `trample.rs` | Lasting marks on the ground: a wrap-around 128-tile map, stamps, slow fading, a CPU ledger |
| `ecology.rs`, `water_data.rs` | One texel a tile, worked out on the CPU at `set_terrain` |
| `rock.rs`, `surface.rs`, `detail.rs` | Ground, cliff and scenery textures; `rock.rs` also assembles the world shader text (`world_source_for`) and holds `RELIEF_MAX` |
| `look.rs` | `Look` (all colours and light numbers), presets, the day cycle, weather and land blends, the F10 knobs |
| `looks.rs` | `OtherLooks`: the pipelines of the other quality text, made when the tier changes |
| `variant.rs` | Picks lines of WGSL by `//#if high`, `//#else`, `//#endif` |
| `quality.rs` | `Tier`, the quality lanes in `Globals`, the governor's `SHED_ORDER` |
| `post.rs`, `grade_lut.rs` | Glow chain, composite, the 32-cubed grade table |
| `particles.rs`, `particle_atlas.rs` | A 32,768 slot ring drawn with closed-form motion, and its painted atlas |
| `effects.rs`, `effects/ambient.rs` | CPU recipes: dust, sparks, smoke, fire, weather, footsteps, light flashes, stamps |
| `particles/battle_fx.rs`, `effects/sheets.rs` | The realistic look's fire, smoke, dust, bursts, liquids and glass from animated picture sheets, and the recipes that make them (docs/30, "Battle effects from picture sheets") |
| `particles/spells.rs`, `shaders/spells.wgsl`, `effects/magic.rs` | The realistic look's spells: figures laid over the ground (`Sigil`) and bands in the air (`Ribbon`), and the particles that go with them. The game's side is `gc_game/src/spells.rs` (one score per ability and power), `draw_spells.rs` and `missiles.rs` (docs/30, "Spells, powers, missiles") |
| `budget.rs` | Who is coarsened and left out when the soldiers pass the skinning budget |
| `still.rs` | The kept meshes of what stands still on the GPU: their buffers and what makes them |
| `still_plan.rs` | The same without a GPU: which meshes are kept, the order figures are drawn from them, when they go in the kept shadow map |
| `screen.rs` | Where a frame goes: the window, or an image in memory for picture tests |
| `lights.rs` | Point lights (24, or 40 on Ultra), a uniform array, no shadows |
| `ui_text.rs` | The UI pass: its quads, and the atlas of glyphs rasterised through `gc_type` |
| `overlay.rs`, `debug_font.rs` | `UiQuad`, and the developer overlay's text |
| `timing.rs` | `GpuTimer`: timestamps, read back a few frames later |
| `upload.rs` | Staged uploads in 32 MB steps |

Shaders (`src/shaders`): `world.wgsl` holds terrain, water, soldiers, boxes, sky, posing, skinning
and all shared light, fog and noise functions. `scenery.wgsl` and `particles.wgsl` are appended to
the same text, so they can call those functions. `world_ultra`, `scenery_ultra`, `soldier_ultra`
and `shadow_ultra` are pieces spliced in for Ultra. `post`, `trample`, `contact`, `overlay`
and `ui` stand alone.

## Quality tiers

`Tier::Standard` serves Battery and Balanced, then `High`, then `Ultra`. Standard is the floor and
its shader text must not change by accident: `the_standard_text_has_none_of_the_high_looks`
guards it. High and Standard are two texts of one file; both sets of pipelines can exist at once,
one of them in `OtherLooks`. Ultra splices more text in and adds packs loaded from disk.

In the realistic look (`GC_REAL=1`) Standard is not used: Battery, Balanced and High draw at
`Tier::High` with the Ultra ground, and `Quality::spend` (a `Spend`) says how much of the look each
pays for. The table is in docs/12, "The realistic look at each setting".

The governor (`quality.rs`) sheds Ultra and High looks one step at a time when the GPU is late:
shafts first, then the near shadow map, then soft shadow edges, then smaller things. Balanced can
lower the world's resolution. A new expensive look needs a step in `SHED_ORDER` and a lane to
switch it off.

## A frame, pass by pass

| # | Pass | Target | When |
|---|---|---|---|
| 1 | "skin soldiers": `cs_pose` (a workgroup per soldier), `cs_skin` (a thread per vertex) | storage buffers | every frame with soldiers |
| 2 | contact field | 512² R8 | High and up, when scenery or the square changed |
| 3 | ground marks | trample map, RGBA8 | High and up, when there are stamps, scrolls or fading |
| 4 | sun shadow | 2048² Depth16 | every frame. Moving camera: all casters, cleared. Still camera: copy of the kept map, then only what moves |
| 5 | sun shadow near | 2048² Depth16 | Ultra, every frame |
| 6 | kept ground clear | two RGBA32Uint, screen size | the frame the ground is kept |
| 6b | ground's depth | Depth32 and RG16F, the world's size | where frames are gathered (`temporal.rs`, the realistic look) |
| 7 | world | HDR (RG11B10 or RGBA16F), 4x MSAA, Depth32 (one sample, with a stencil, where frames are gathered) | every frame |
| 8 | glow: down then up | up to 6 halved levels | every frame |
| 9 | screen: composite, UI, dev text | the window | every frame |

Inside the world pass: scenery, soldiers, terrain, boxes, contact patches, sky, particles. The
ground comes after what stands on it so its dear pixels fail the depth test. In the realistic look it
is two triangles over the whole screen, one that lays down its depth and marks where it shows and one
that shades the marks, for as small triangles its shader ran 1.7 times a pixel (`ground_once.rs`).
Only the ground has a depth pre-pass, and there is no indirect drawing. The multisampled colour and depth are `TRANSIENT`, cleared and
discarded, which on Apple GPUs means they never touch memory. First of all
the mask (`covered.rs`): the HUD's opaque islands (`set_covered`, after each `set_ui`, which forgets
them) are drawn at the nearest depth with colour writes off, so nothing under them is shaded; the
composite leaves them out with scissors. Each is a little smaller than what covers it, because the
shake and the tilt-shift blur read past what shows. `Cull` also leaves out figures
and scenery wholly under the minimap's and the grid's, which stand on every frame of the HUD (the
tray may be gone by the time the frame is drawn). The shadow map and the kept ground do not know
of them.

## Soldiers end to end

- `Art` (`gc_game/src/art.rs`) buckets instances by model, level, whether on screen and
  whether dead or settled. `LodView::place` asks `Cull::shown`, then picks the level by how many pixels tall
  the figure is (`LOD_PIXELS`: 100, 40, 16).
  A level may be a far mesh (`ModelVertex::is_coarse`, marked by `COARSE_MARK`): no material, its albedo,
  team share and grey, roughness, metal, occlusion and glow in the vertex. `Level::textured` sends it to the
  vertex colour pipelines, where `far_paint` and `far_lit` in `world.wgsl` colour and light it as the
  textured shader does (without the High hem and surface detail). Where a normal points well away from the eye,
  `fs_soldier` turns it: the two sides of a thin sheet share one. `gc_artbake` makes them for
  soldiers where one stays close to the textured mesh in pictures; the building packs have none. A level
  finer than such a mesh casts level 1's shadow (`level_vertices`), whose vertices are level 0's too.
- `Art::finish` lays the buckets out as the ghost, then still models, the living and the dead, one
  `SoldierBatch` each, with what it is and how far off it is.
- `SoldiersGpu::prepare` turns batches into runs. If the frame needs more than `SKIN_VERTICES`
  (4 Mi) or `PALETTE_BONES` (1 Mi), `budget::fit` (plain data, unit tested) coarsens and then thins:
  shadow-only figures first, then the dead, the living, and still models last, the farthest first,
  and the men nearest the eye last of the living. A thinned run keeps the same men from frame to
  frame (`steady_key`), uploaded over its range. `RenderStats::dropped` counts them, the dev
  overlay shows it and the game logs it once a match.
- Each run becomes a `Job`. `cs_pose` blends two animation rows, adds look-at, foot planting and
  leaning, and writes 3x4 bone matrices to the palette. `cs_skin` writes 24 bytes a vertex: world
  position, then packed normal and tangent.
- `vs_soldier_textured` and `vs_soldier_depth` find a vertex through `skin_origin[instance] +
  vertex_index`. There is no skinning in any vertex shader.
- `level_vertices` lays each model's vertices out so that those of a level's mesh and of its shadow
  mesh (never finer than level 2), and no others, lie together: a level poses only its own. Levels
  share vertices (`share`); one is copied out only where it would not lie together, 2% of them.
- The skinning pass binds the vertices in two parts, or in six on a GPU that binds under 1 GB at
  once and has the storage buffers to spare (`vertex_bindings`): lavapipe binds 128 MB, and four
  factions have about 600 MB.

## What stands still

The settled dead, and buildings and wall pieces at rest, are posed once and drawn instanced.

- The game says which figures stand still (`Buckets::push_settled`, `SoldierBatch::settled`):
  a body that is not sinking, lies where it comes to rest and has played its death out; a
  finished building that is not shaking or burning and whose model holds one pose
  (`Art::steady`). A gate's leaves count only fully open or shut. Anything else is skinned.
- A kept mesh is keyed by model, level of detail and pose (`still_plan::Key`), in the model's own
  space. `cs_skin_still` writes it, and `vs_still`, `vs_still_textured` and `vs_still_depth` place
  it from the same `SoldierInstance` the skinned path reads, through the function `cs_skin` uses
  (`placed`). A pose that turns the head, bends the feet or plays a move on top has no key.
- `plan_still` puts each settled run's figures with a kept mesh in front, grouped by mesh, and
  hands the rest to the skinned runs, so each figure is in exactly one path in any frame. At most
  `MAKES_A_FRAME` meshes are made in a frame, the most wanted first.
- The cache holds at most `STILL_CACHE_BYTES` (48 MB; 16 MB on Battery), grown as needed, and
  drops the least recently drawn, never one this frame draws. A new map and new models empty it.
- The height of the ground under a figure is worked out once a frame for each (`cs_still_ground`),
  not for each vertex.
- Kept and skinned figures share one budget of vertices drawn (`SKIN_VERTICES`), so a frame never
  draws more than the skinned path would. The dead give way first, the farthest before the near.
- Planning costs the processor 0.44 ms for 30,000 settled figures (`planning_bench`).
- Once the kept figures and their places have held for `QUIET_FRAMES` frames they go into the
  kept shadow map (`StillKey::figures`); until then they are drawn with what moves.
- `--no-still-cache` skins everything, to compare. The picture test
  `gc_game/src/still_pictures.rs` draws both ways into an image and compares them.

## Terrain

- No vertex buffer. `vs_terrain` works out each corner from the vertex index and reads the height
  texture. Chunks are 32 tiles a side with 4 levels; each instance carries its own level and its
  four neighbours', and the shader drops edge vertices onto the coarser neighbour's line.
- `ground_material` decides what the ground is (colour, normal, roughness, wetness, grass).
  `light_ground` lights it and draws water over it. The split exists so the first half can be kept.
- `height_at` is four texel loads and a mix. `river_at` is four more.

## What is kept between frames

- **Shadow map of what holds still** (`StillKey`): terrain, scenery that does not sway, and the
  figures that have stood still a while. Used only once the camera has held still for a frame.
- **Posed meshes** of what stands still (`still.rs`), above.
- **Kept ground** (`GroundKey`): 32 bytes a pixel. `fs_terrain_keep` writes it,
  `fs_terrain_kept` reads it and checks a tag and the distance, falling back to the full shader.
- **Contact field**, **ecology map**, **water data**, **trample map**.

If you add an input to a shader whose output is kept, add it to the key, or the picture goes stale
until the camera moves.

## Invariants

- `MODEL_SCHEMA` (`gc_assets::model`) must match the packs. A change to `ModelVertex` or
  `ModelRecord` bumps it and re-bakes every pack.
- Rust structs mirrored by hand in WGSL: `Globals`, `NearShadow`, the marks and post uniforms,
  `Job`, `SoldierInstance` (64 bytes), `SceneryInstance` (28), `BoxInstance` (36), `UiQuad` (16).
  Layout tests catch size changes, not swapped fields. Append, do not insert.
- Constants mirrored in WGSL: penumbra numbers, `FALL_SCALE`, `FLOW_SCALE`, the trample window,
  `POSE_ROW`, `POSE_GROUP`, workgroup sizes, `INSTANCE_WORDS`.
- Batches must not share instances (`prepare` asserts it): each instance has one origin.
- At most `MAX_JOBS` (16,383) runs a frame, twenty-four a model for some 650 models; past it runs are left out, the last first.
- The posing passes already bind 8 storage buffers, the portable limit. New per-soldier data has
  to go in an existing buffer.
- Shadow squares slide by whole texels and never turn, so shadow edges do not crawl. The sun only
  steps 12 times a game hour for the same reason.
- Shader derivatives must stay in uniform control flow. Two struct shapes are avoided on purpose:
  barriers after early returns (the Windows software driver) and constant structs (Metal).
- Every frame must submit even when hidden, or readbacks and fences stall.
- Standard may not get slower (docs/12). High and Ultra answer to the governor.

## Where to make common changes

| To change | Go to |
|---|---|
| A colour, sun angle, fog, grade | `look.rs`: a preset or `LandAir`. Try it live with F10 first |
| What ground looks like | `ground_material` in `world.wgsl`; `world_ultra.wgsl` for Ultra. Update `GroundKey` if it reads something new |
| Water | `water_standard` (Standard), `water_rebuilt` (High and up), `water_data.rs` for baked maps |
| A new effect | a recipe in `effects.rs`, a cell in `particle_atlas.rs`, a call from `gc_game` |
| A big effect's sheet version | `effects/sheets.rs`; a new sheet goes in `gc_assets::effects::SHEETS` and `Shape`, in the same order |
| A new lasting mark | a stamp kind in `trample.rs` and its look in `world.wgsl` |
| When a level of detail switches | `LOD_PIXELS` in `gc_game/src/art.rs`; scenery's `lod_for` in `gc_game/src/scenery.rs` |
| What is drawn at all | `Cull` in `lib.rs`; callers use `shown`, `sees`, `on_screen` or `in_view` |
| A per-figure flag | `SoldierInstance::flags`, `models::pose_flags`, `instance_tip` and friends in WGSL |
| A new costly look | a tier check, a lane in `quality.rs`, a place in `SHED_ORDER`, a line in docs/12 |
| A new pass | `Renderer::render`, plus a `GpuTimer` name so `--gpu-times` shows it |

## Gotchas

- **A caster off screen is kept only for its shadow.** `Cull::shown` says `Screen`, `ShadowOnly`
  (in the sun's map, and its sphere swept down the light to the lowest ground in view touches the
  camera's planes) or `Hidden`; `sees` is anything but `Hidden`. Batches of both soldiers and
  scenery carry `on_screen`, and the world and contact passes skip the others.
- **`lod_for` clamps depth to 1 tile**, so a figure beside or behind the eye would measure as huge.
  `LodView` picks the level of a shadow-only figure by distance, at `SHADOW_MIN_LOD` or coarser.
- **The vertex budget is shared.** Units, corpses, buildings and walls all draw from it, and
  `budget::fit` says who gives way. See `docs/next-level/render.md`.
- **Still models are culled by their own reach** (`buildings::Looks::reach`, the farthest vertex
  from the origin), not by their height: low wide pieces such as siege ramp decks are far wider
  than tall. Soldiers are culled by how far any of their moves takes them (`models::posed_reach`):
  the Skyglass hovers four times its height up.
- **All timings in the docs come from a software renderer** (lavapipe). It has no tile memory and
  no real memory bus, so vertex and bandwidth costs look smaller, and MSAA larger, than on a Mac.
- **Changing tier in a running game makes pipelines on the main thread** (`refresh_other`), which
  its own comment calls a hitch of seconds.
- **Scenery and particle modules re-parse the whole world text.** An error in `world.wgsl` shows up
  in all three.
- **Naga adds checks.** Buffer and texture reads get clamps, and loops get counters, on Metal and
  DX12. The WGSL you read is not quite what runs.
- `RenderStats` counts soldiers drawn in the world pass, so shadow-only figures are not in it.

## Tests and what they guard

| Test (all in `gc_render` unless said) | Guards |
|---|---|
| `shaders_validate` | every text variant parses and validates |
| `the_standard_text_has_none_of_the_high_looks` | the low tier stays as it was |
| `globals_layout_is_stable`, `the_near_shadow_uniform_matches_its_shader_struct`, `the_grade_uniform_matches_the_shaders` | Rust and WGSL structs |
| instance size tests | vertex layouts |
| chunk level and crack tests in `lib.rs` | no gaps between terrain levels |
| `level_vertices` tests in `soldiers.rs` | each level holds just what its meshes use |
| rig tests | posing on the CPU agrees with the tables |
| shadow fit tests in `shadows.rs` | the square covers the view and slides by texels |
| `settle.rs` tests | keep, use and drop in the right frames |
| `still_plan.rs` tests | the cache's budget and eviction, figures without a mesh fall back, when casters go in the kept map |
| `the_world_beside_opaque_interface_looks_the_same` (`gc_game`) | the mask changes no pixel beside the islands, shaken, blurred, at half resolution and after one goes. Needs a GPU |
| `kept_meshes_draw_as_the_skinned_path_draws_them` (`gc_game`) | both paths give the same picture; a new map empties the cache. Needs a GPU, and passes without looking where there is none |
| shed order tests in `quality.rs` | the governor's ladder |
| trample tests (seam, clear rectangles, ledger, fading stripes) | the wrap-around map |
| `the_world_shader_reads_the_same_square_and_cap`, `the_shader_agrees_with_the_function` | the contact field |
| `the_sun_holds_still_for_five_minutes_of_the_clock_at_a_time`, `every_preset_has_a_sun_above_the_horizon` | what the kept shadow map relies on |
| `marks_do_not_change_the_particles`, `standard_makes_the_plain_fire_and_nothing_new`, `high_fire_covers_no_more_screen_than_standards` | effects per tier |

`budget.rs` tests who gives way; nothing asserts a given battle leaves no figure out.

## Looking at it while it runs

- `--gpu-times` (with `--frames N`, which stops after N frames) prints time per pass, and the
  last frame's vertices posed and drawn, instance bytes and kept meshes.
  `--hidden-frames N` leaves the last N undrawn, as a hidden window would.
- `--look NAME`, `--lod N` (force a level), `--showroom`, `--no-shadows`, `--no-kept-ground`, `--no-still-cache`,
  `--no-caster-sweep`,
  `--ultra-relief off`, `--ultra-shadows on|off`.
- `GC_STILL_AT`, `GC_PLAY_FROM`, `GC_HOLD_CAMERA` fix the camera and the moment for comparisons.
  `GC_SHADOW_NEAR_MARK` tints Ultra's near square.
- `GC_FX_STATS=1` prints how much of the screen the battle effects cover, `GC_FX_SHEETS=0` goes back
  to the small particles, and `GC_FX_HURT=0.2` draws every building as badly hurt, all to compare and tune.
- F9 steps through the looks, F10 opens the look panel, F11 (or backquote) shows the dev overlay,
  which prints soldiers posed,
  triangles, draw calls and "NOT DRAWN: over capacity".
- Before a push: `scripts/pre-pr-check.sh`. Screenshots of real matches come from
  `.github/workflows/batch.yml`.
