# 31 · Surface detail

*Idea 21, parts 1 and 4 (Mario, 2026-10-23, "less flat textures, at minimal cost"). Part 1 is a small set of repeating detail textures shared by every building and unit; part 4 is a stronger bake. Part 2 (ground textures) and part 5 (the same detail on scenery) belong to the Living ground thread, which reuses what is described here. See the [restart plan](29-restart-plan.md).*

## The problem

A building's baked atlas is 512 × 512 texels for a whole 5 × 5 building (bakes are made at 1024 and shrunk), so close up the stone, timber and cloth are soft and smooth. More atlas resolution would cost memory in every pack (a material is about 1 MB today). Repeating detail costs almost nothing: fifteen small textures serve everything.

## How it works

- **Fifteen surface classes** ([`gc_assets::detail`](../crates/gc_assets/src/detail.rs)): stone, brick, wood, planks, plaster, tile, cloth, leather, iron, bronze, bone, chitin, organic, crystal, earth. Each is two 256 × 256 layers, BC7-compressed with mips, 2.5 MB for all in `assets/detail.pak`. The first layer holds a colour change (grey 0.5 leaves the baked colour alone, the shader multiplies by twice the value) and a cavity (1 open, lower darkens); the second holds a normal's x and y, a roughness change and a height (not read yet; it is there for blending classes by height). The relief layer's mips are averaged as plain values, so its tilt flattens with distance. Both are linear.
- **Each face says what it wears.** A model's vertices carry two classes (four bits each), a mix between them, and how many times the detail repeats across the model's atlas (a four-bit code, 2 to about 584, half again more each step). They live in the two padding bytes of `ModelVertex` (the normal's fourth byte, and the colour's alpha), so the vertex stays 32 bytes, the model schema stays 4, and every pack baked before detail existed still loads and simply has none (zero classes).
- **The baker works the repeat out.** `gc_artbake` takes the area-weighted median over a model's triangles of the metres of surface per unit of atlas, divides by the model's `detail_tile` (metres per repeat, 0.5 for buildings) and writes the nearest code. The median keeps the shrunken plinth faces below the ground from deciding it.
- **The shader layers it** (`fs_soldier_textured`, `world.wgsl`): it samples the class's two layers at the atlas coordinate times the repeat (with the atlas's own derivatives; mips flatten it with distance, and the shader fades it out and skips the samples once a pixel covers more than 1/8 of a repeat), multiplies the colour, adds the detail normal's x and y to the baked normal's, shifts the roughness and multiplies the occlusion by the cavity. A second class is blended in by the mix. Detail is applied to buildings and textured soldiers alike. A GPU without BC7 (the same ones that fall back to vertex colours) binds a texture of neutral texels, so nothing changes.
- **Sources and generator.** `assets-src/detail/<class>_d.png` and `<class>_n.png` are made by `python3 -I scripts/gen_detail.py` (numpy and Pillow; procedural, seamless, deterministic, so no licence question). `cargo run --release -p gc_artbake -- --detail` bakes `assets/detail.pak` and its manifest; CI runs it with `--check`. To change a class, edit the generator, rerun both, commit the images, pack and manifest together.
- **A model asks for detail** with `detail_tile: Some(0.5)` in its `assets-src` config entry; its glTF carries each face's classes as `COLOR_0` (red and green are the two classes in fifteenths, blue the mix). Models without `detail_tile` ignore `COLOR_0` (some carry real vertex colours).

## Which class a material wears

The building baker (`design/buildings/source/surfaces.py` in the shared folder) picks it from the procedural material, so no building script names one: the bump kind (`bricks`, `tiles`, `planks`, `grain`, `cloth`), then fragments of the material's name for the plain `noise` bump (plaster, bone, verdigris, iron, carapace, flesh, frost, earth, stone), and glowing materials (lamps, windows, veins) wear none. `bkit.mat()` stores the bump kind on the material for it. `CLASSES` there and `DetailClass` in `gc_assets` must stay in step.

## The stronger bake (idea 21 part 4)

`design/buildings/source/bake.py` (the one before it is kept as `bake_v1.py`) now:

- darkens crevices: a second, short-range occlusion pass (0.14 tiles) multiplies into the occlusion map and dirties the colour where seams meet (`CREVICE_*`);
- shifts every part's value and hue a little (±7% and ±3%, repeatable from its name), so a wall of one material reads as many blocks (`TINT_*`);
- leans every baked normal 1.6 times further from flat (`NORMAL_GAIN`);
- writes each face's surface classes into the glTF.

Re-baking every building (about 4 minutes for a main building on four cores) is the second pull request; the units follow with the animation engine, because both touch the model pack.

## Built so far

Detail textures, the vertex tags, the shader layering, the renderer upload and the baker are built. The units are re-baked. **Built (2026-10-27):** the 46 faction buildings (the `brood`, `choir`, `concord`, `ember` and `ember-defences` packs) now load the stronger bake, which was made on 2026-10-23 into the shared folder's `grubcraft/buildings-detail/`, with `detail_tile: Some(0.5)`, so their stone, timber and cloth carry the shared detail textures. The `fortifications` pack (the gatehouses) and `creatures` keep their first bake, since no stronger bake was made for them. The scenery pack is re-baked with the stronger bake's colour variation (by place, not by part: see [25](25-scenery-models.md#pipeline)); scenery keeps its own bark, foliage and Rock035 detail arrays rather than `detail.pak`, because the two sets look alike at scenery's distance and moving would change nothing a player sees.

## Close-up detail for first person (2026-11-29)

Mario, 2026-11-29: "I want textures etc to look a lot better in first person." From a hero's eye (F6, [46](46-first-person-hero.md)) the ground, rocks and bushes are a few paces away, and four things were flat. All of them are render only (no `SIM_VERSION` change), work from the position or the model's own space with no new textures, and fade out before a pixel is too wide to show them. The ground's grit also needs the eye within 6 tiles of the ground, so the strategy camera runs none of it (its closest zoom is higher).

- **Pebbles wear stone.** The `pebbles` scenery model was the one stone with `detail: NONE`, so it drew as flat grey; it now uses `STONE` (Rock035's grain, as scree does). The well and the bone ribs take `STONE` and the log piles and wattle fence `BROADLEAF` (bark), also in `gc_game::scenery`'s catalogue.
- **Grit on bare ground** (`close_grit` in `world.wgsl`, `fs_terrain`). Three sizes of pebble (cells of 0.07, 0.2 and 0.4 tiles, each with its own radius, tone, dome slope for the light and a dark ring where it settles in), crumbs and clods (a small noise leaned into the normal, lit from the side by a low sun) and grain in the dirt. It is worked out only where a pixel covers under `GRIT_FAR` (0.03) tiles of ground, each size fading before its pebbles shrink to a pixel, so from the ride's height it begins a few paces out, and only with the eye under `GRIT_EYE_HEIGHT` (6 tiles) above the ground. Turf takes a fifth of the pebbles and little grain (`soil` is 0.15 on grass). Pebbles are drawn with an edge about a pixel wide, so they do not shimmer as they fade. It goes under habitat patterns, marks, lands and snow: they cover its colour, and a faction's land also covers its bumps.
- **Leaves, grass and rocks** (`scenery.wgsl`). Within 16 tiles a second leaf lookup, 3.3 times finer and offset from the first, gives a bush leaf-sized grain on top of its soft mottle (two more fetches a pixel, only there). Foliage is darker at the root and a little yellower at the tip, and each clump is its own shade. A rock's foot (the lowest 0.05 tiles of its model, near and far alike) takes on soil and shut-off sky, so it sits in the earth.
- **A mild sharpen in the ride and first person** (`Cinema::sharpen`, `EYE_LEVEL_SHARPEN` 0.7). The composite's contrast-adaptive sharpen, which ran only when the world was drawn smaller than the screen, now also runs at full size while riding (not on the Battery preset), held inside the neighbours' range so nothing rings, and never less than the scale-up's own when dynamic resolution steps the world down.

**Measured** (lavapipe in the cloud container, 1280x760, no MSAA, `--gpu-times --frames 100`, the replay `conquest-heroes-1v1` at its end with `GC_WATCH_FROM=400` and F6, so the view does not move; three runs each): total GPU 235.4 ms before, 247.6 ms after (+5.2%); world pass 173.7 to 180.5 ms (+2%), screen pass 24.6 to 29.0 ms (+4.4 ms, the sharpen's four more texture reads of the whole picture, which a software rasterizer pays far dearer than a GPU's texture units). Without the sharpen the change is about +2%. Nothing here runs in the strategy view.

## Water, stage 1: the tiers and a rebuilt shore (2026-11-29)

The first stage of the next-generation graphics plan. It is render only: no simulation change, no `SIM_VERSION`, `FORMAT_VERSION` or `PROTOCOL_VERSION` bump, and the golden replays are byte for byte as they were. What it needed to be shipped separately is a way to give the heavier looks only to the machines that can pay for them, so the stage has a switch first and water second.

### The tiers

`gc_render::Tier` is `Standard` (Battery and Balanced), `High` and `Ultra`, and `gc_game` sets it every frame from the Graphics preset with `Renderer::set_quality` (`--quality battery|balanced|high|ultra` overrides the saved preset for one run, as the other dev flags do). `Quality::clarity` goes with it: Clarity keeps the water plain, with no sparkle, no light patterns on the bed and no flotsam.

- **Ultra is a new Graphics preset**, after High (`GraphicsPreset::ALL` has four entries). It sizes the world as High does (always full resolution) and thins no effects. A saved settings file with a preset this build does not know loads as the default, Balanced, rather than failing to load (a tolerant `Deserialize`, so a file written by a later build still opens in this one).
- **The switch is a uniform.** `Globals` gained three `vec4`s at its end (`quality`, `wind`, `ext`; 1232 bytes in all, with `globals_layout_is_stable` pinning the offsets). `quality.x` is the tier, `quality.y` Clarity. The shaders branch on the uniform, so changing the preset rebuilds no pipeline. `wind` is the sky's wind (x, z, strength), which the water's chop now follows. `ext.x` is the map-wide rise of the water over its line, which the water's silt reads (the rivers' own rise is in the river map as before).
- **Battery and Balanced draw the picture they drew before**, with one exception that costs nothing (the early-out below). Where the water's colour is not the same as it was, that is a bug to fix, not a choice.

### The early-out (all tiers)

Working out what the ground is (`ground_material`) is most of a ground pixel's cost, and under deep water the water covers all but a few percent of it. The three ground fragment functions now ask `is_deep` first: where the water stands deeper than `deep_water_depth()` (0.45 tile on the standard looks, where the old water covers all but 8%; 0.65 on High and Ultra, whose water lets the bed show by its depth) and there is no cliff, they light a flat stand-in (`deep_bed`: the palette's soil going to grass on high ground, the mud where rain has soaked it, one shadow tap and the valley darkening) instead. Cliffs are left out because their relief is not under the water's level. Against the full ground the stand-in differs by 1.6 steps of 255 on average and 10 at most, in the water's own pixels.

### The water map (`water_data`, bake at load)

`gc_render::water_data::bake` makes one `Rgba8Unorm` texel a tile when the terrain is uploaded (`set_terrain`, binding 21), from the heights and the flow layer the map already has: red the fall (how steeply the water's own level drops across the tile, for white water; it replaces a per-pixel function of 32 texture loads), green and blue the current as a vector along x and z, blurred over a 5 by 5 window of the flowing tiles only (so it runs through the middle of a bend or a fork and a still lake beside a river does not slow it), and alpha the distance to the nearest dry tile up to 32 tiles (a two-pass chamfer distance, for what the shore foam and the current's slowing at the banks read). `gc_render` does not depend on `gc_sim`, so it keeps its own copy of the flow byte's decode (`flow_vector`); `the_renderers_flow_decode_matches_the_simulations` in `gc_game::river_watch` checks all 256 bytes against `gc_sim::Flow` and `DRIFT_PERCENT`, so the two cannot drift apart.

### High: the shore and the water's body (`water_rebuilt`)

- **A soft edge and depth.** The water's cover no longer starts at half at the shore. Light passing through it is taken by Beer-Lambert absorption along the view ray's path through the water (red goes first: `WATER_ABSORB` 5.5, 2.4, 1.8 a tile), with a little haze from the edge on so the shore reads, so the bed shows clear in the shallows and the water's own colour in the deep. The water's colour takes a third of the hue of the land's grass beside it, and autumn's leaf tannin warms it (`water_albedo`).
- **The true surface point.** The ripples and the sky are worked out where the view ray meets the water's surface, not straight above the ground pixel (`surface_point`), so the ripples sit still against the bank as the camera moves.
- **Fresnel.** Schlick's, from 7% (the sky is half of how water looks from above; the true 2% looked black and teal), with the sky and the cloud banks in the mirror and half as much of it in a flood.
- **Swash foam.** A thin line of white where the water meets the bank (`shore_foam`), wider where the bank is shallow, drifting with the wind's chop, lit as the water's top; Clarity thins it.
- **A wet bank.** The ground just above the water, down to 0.16 tile, is darker and takes the sun's highlight (`wet_bank`, in `light_ground`), raggedly, so the edge is a band rather than a line. Snow and ice do not get it.
- **Flow ripples.** Where the flow layer says the water runs, the ripples are carried along it in two phases that cross-fade (a flow map, `flow_normal`: 0.9 tile in 1.8 s), slower toward the banks and doubled in a flood as the simulation's drift is. Still water keeps the wind's chop, now leaning the way the wind blows.
- **Rapids and flotsam.** Streaks of white where the current is fast (`rapids`), and small flecks carried with it (`flotsam`, not under Clarity).
- **Glint anti-aliasing.** The sun's highlight is widened with the distance and with the pixel's size (ripples under a pixel average into a rougher surface), so it does not shimmer, and is capped to what bloom can take.
- **Firelight on the water.** The same lights as `local_lights` (same falls and flicker) light the water's body a little and leave a streak of reflection toward each.

### Flood silt and froth (High and Ultra)

Where the rise over the water's own level (the river map's red less its green, plus `ext.x`) passes a few hundredths of a tile the water turns to silt: a patchy brown (`SILT_BODY`) that takes the light as the body does and hides the bed (absorption is four times as strong, the haze half), with half the mirror. Froth gathers where the rise is steep, at the front of a swell, and streaks of rapids over a swollen river. In storm light a silted river reads as pale grey-tan rather than brown, as the standard water already did under a storm sky; the brown shows in sun.

### Ultra

Ultra adds two looks on top of High, and both are mild:

- **Caustics** on the bed in sunlit shallows (`caustics`, a warped ridged noise that moves, only where the sun reaches the water and the bed is shallower than 0.9 tile).
- **Glitter** on the sun's path (`glitter`): a hash grid of small tilted facets, a few of them flashing where they mirror the sun to the eye, only round the sun's path and gone where a facet is under a pixel wide. Not under Clarity.

At the strategy camera Ultra is hard to tell from High: in a sunlit scene the two differ by 0.1% of the picture, in a few hundred sparkles near the sun's path. It is meant for a close view (first person, or the closest zoom).

### Measured

Lavapipe (software Vulkan) in the cloud container, 1280x720, no MSAA, `--gpu-times --frames 100`, with `GC_WATCH_FROM=400`, so the camera does not move, and the baseline built from the same `origin/main` the branch started from. Only whole-pass times mean anything on a software rasterizer, and its run-to-run noise is about 3 to 4%, which is larger than anything here.

The replay `conquest-heroes-1v1` at its end, strategy view, the pond with the island in the middle of the picture (water is about 7% of the pixels). Three runs each, total GPU ms a frame (world pass in brackets):

| Build | Run 1 | Run 2 | Run 3 | Mean |
|---|---|---|---|---|
| main (before) | 298.1 (223.7) | 301.2 (225.3) | 302.9 (227.6) | 300.7 (225.5) |
| Balanced | 295.1 (221.1) | 313.6 (237.0) | 299.4 (224.7) | 302.7 (227.6) |
| High | 297.2 (223.0) | 305.3 (229.8) | 308.0 (232.2) | 303.5 (228.3) |
| Ultra | 299.9 (226.3) | 302.8 (228.2) | 307.6 (231.2) | 303.4 (228.6) |

The same replay from the hero's eye, turned to look across the pond (the water fills the lower half of the picture), two runs each, 1280x720: main 237.5 and 246.5; Balanced 225.0 and 230.0; High 226.4 and 234.2; Ultra 237.0 and 237.9. The terrain pass, which holds the ground and the water, is 2.5 ms in both of main's runs and 2.3 to 2.5 ms in every run of the new build. Read plainly: Balanced is the same as main in the strategy view (median 299.4 against 301.2; its mean is higher only because of one slow run) and faster from the hero's eye (about 5%, the early-out where the water covers most of the picture), and High and Ultra are inside the noise of main on this scene. The water is a small part of a frame here (scenery and soldiers are three quarters of it), so the measurement says the new water is not expensive, not that it is free; on a real GPU, a view with a lake or a wide river over most of the screen is where it would show first, and nobody has measured that yet.

Real-game screenshots, before and after, are in `/mnt/project-files/screenshots/graphics-stage1/` (not in the repository): the strategy view of the pond, the hero's eye at the pond, a river at noon, and a river under a storm.

### Not done in this stage

The adapter preference (a discrete GPU before an integrated one), the `Capabilities` struct the plan's later stages read, the frame-time governor that would move the tier by itself, and moving the settings before the renderer is built: none of these were needed for the tier switch, and the first needs hardware to test on that the cloud container does not have. The water's firelight is checked only against a forced test light (no replay has a fire beside water at night), and the glitter and the caustics only in the sunlit scenes above.
