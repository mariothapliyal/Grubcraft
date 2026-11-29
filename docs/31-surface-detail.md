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
