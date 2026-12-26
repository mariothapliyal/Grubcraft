# 52 · Model deliveries

How a hand-made model gets into a pack: what a delivery holds, the check it must pass, and the baker's settings for it. Built 2026-12-25 for the graphics revamp. Models from before it bake to the same bytes as ever (but for a pack with matched kills, which also gets a table of their halves).

## What a delivery is

A folder named after the model (`katana-samurai/`), holding:

- `katana-samurai_lod0.glb` to `_lod3.glb`: four levels of detail, each made by hand, on the same joints under the same names, all standing in the same place.
- `albedo.png`, `normal.png` (OpenGL, green up), `orm.png` (occlusion, roughness, metalness), `team.png` (white takes the team colour), and where wanted `emissive.png` and `glass.png` (linear: red is clearness, green thickness, blue brightness within; for the Choir). All square, 1024, 2048 or 4096 a side, on one UV set.
- Any other looks of it, four levels each, on the same maps: `dojo_stage1_lod0.glb`, `dojo_damaged_lod0.glb`, `dojo_pieces_lod0.glb`. Another man of the same unit is a folder of his own ending in a letter: `katana-samurai-b/`.

Clips are read from level 0 only. A glTF may point at maps in another folder (`../_trees/albedo.png`), so that many models share one set.

**Trees and plants** differ: the albedo's alpha is the leaves' shape; there is no team map; `COLOR_0` holds baked shade (red, green, blue) and how far the wind sways the vertex (alpha, 0 at the root, 1 at the tips); and the leaves' other looks are more albedo maps beside the summer one, `albedo_spring.png`, `_autumn`, `_winter`, `_snow` and `_charred`.

## The check

```
cargo run --release -p gc_artbake -- --check-model DIR [--check-model DIR ...]
    [--kind unit|building|wall|gate|tower|tree|plant|prop] [--like "Game Name"] [--triangles A,B,C,D]
```

It knows the model by the folder's name; `--kind` or `--like` say it otherwise. It prints PASS or FAIL for each folder, with every fault, and exits 1 if any failed. A fault is:

| What | Limit |
| --- | --- |
| Files | a level or a needed map missing, a file misnamed, a map cut short, not square or of another size; a plant's albedo with nothing see-through in it |
| Joints | not the ones the current model has, by name, parent and rest pose; lower levels not on level 0's |
| Clips | one the game plays is not in level 0 |
| Weights | a vertex on more than 4 bones, or on none |
| Triangles | over 1.5 times the target, or under half of it (the finished model); a level with more than the one before |
| Vertices | over 65,536 different ones in the four levels together |
| Holes | over 1.5%, 2%, 4% and 8% of the picture at levels 0 to 3, in the worst of 25 views. Backs of faces are not drawn, so a face turned away is a hole |
| Doorway | a gate's narrower than the widest unit or a column two abreast, at any level, measured as the game's clearance check does ([40](40-real-play-checks.md)) |
| Size | a building past its footprint (a ramp or bridge row is 5 tiles by 1, a dam's 4 by 1), a walking unit wider than any gate, anything further than 8 tiles from its origin |
| Mesh | no normals, tangents or texture coordinates, a second UV set, coordinates outside the atlas; a plant without `COLOR_0` |

It looks at the rest pose, not the clips, and cannot tell which way a model faces.

## The baker's settings

In `assets-src/models.ron` or `assets-src/buildings/*.ron`:

```ron
(
    name: "Katana Samurai",
    source: "shared:revamp/ember/katana-samurai/katana-samurai_lod0.glb",
    made_lods: true,        // _lod1 to _lod3 are beside it; no lod_triangles
    sized_like: Some("shared:grubcraft/ember/katana-samurai/katana-samurai.glb"),
    height: 1.6,            // today's, of the model it is sized like
    clips: { … },
    textures: Some((
        albedo: "…/albedo.png", team: Some("…/team.png"), normal: Some("…/normal.png"), orm: Some("…/orm.png"),
    )),
),
```

- **`made_lods`** bakes the four levels as they are: nothing is simplified, and no far mesh in vertex colours is made for a soldier's levels 2 and 3. Every level is turned and scaled as level 0 is.
- **`sized_like`** names today's source, and draws the new model at that one's scale. A model that is not `keep_origin` is scaled to `height` from the ground to its topmost point, spears and banners too, so one made anew with a lower banner would otherwise be drawn as a bigger man (the Usurer by 13%, the Gnawer 11% smaller). The baker says which heights it changed by over 2%. A `keep_origin` model is in tiles; the siege towers' looks and pieces are delivered in metres, so they need `scale: 0.606`.
- **The maps' size in the pack** is 512, 1024, 2048 or 4096 texels a side, from [`assets-src/map-sizes.ron`](../assets-src/map-sizes.ron), the one list for every model with `made_lods`. Bigger maps are shrunk to it, so nobody has to deliver a model again to change its size. `textures.side` overrides it for one model. After a change to the list, `gc_artbake --check` names the packs to bake again.
- **`half_glow: true`** in the same list stores the emission and metalness layer at half its side, for every material the list sizes that is over 512. It is off until the renderer reads such packs. It takes a sixth to a quarter off a material and nothing else changes, so turning it off and baking again undoes it. `textures.half_glow` does it for one model.
- **`textures.cutout`** takes the albedo's alpha as the leaves' shape. The pack's full size and every mip keep the delivered map's share of leaf at a cutoff of 0.4, so trees do not go bald with distance, and what is painted in the holes never bleeds into the leaves.
- **`textures.shaded`** reads `COLOR_0` as shade and sway. It cannot go with `detail_tile`, which reads surface classes from it.
- **`textures.seasons: ["Autumn", "Snow"]`** and **`textures.glass`** add their layers.

Models whose `textures` are word for word the same share one material, whatever folder they are in.

## Memory

A match holds only the families of models it has a use for ("How it works" below), but a late one may come to have most of them. The whole game is to run in 6 GB, and `gc_artbake` refuses, before it starts, to bake a pack that would bring the maps of all packs over what they take today and a little room: 210 MB for the packs in git, 1,700 MB for the revamp's in `assets/revamp`, which take 1,628 MB (`budget.rs`; a test holds the packs that are there to it). A new model that does not fit needs smaller maps, or the limit raised on purpose.

| Side | One material of 3 layers | 235 of them |
| --- | --- | --- |
| 512 (today; 187 materials, 0.2 GB) | 1.0 MB | 0.25 GB |
| 1024 | 4.2 MB | 1.0 GB |
| 2048 | 16.8 MB | 3.9 GB: too much |
| 4096 | 67 MB | |

So **1024 is the usual size, and 2048 is for the models that need it**, by the list in `assets-src/map-sizes.ron`. The camera comes no closer than 14 tiles, where a tile is about 122 pixels tall on a 1080p screen. The list gives each model the smallest size that has 70 texels or more a tile. The big buildings are the ones that need 2048: a man has 200 to 400 texels a tile at 1024, a town hall 30 to 50 and a tower 25. A season or a glass layer costs a third of a material more. GitHub takes no file over 100 MB, and the baker warns when a pack passes that.

What the revamp's packs came to on 2026-12-25, with every delivery in (MB):

| | In the packs | Zipped | Maps on the card | The same, `half_glow` |
| --- | --- | --- | --- | --- |
| The first match: Ember, scenery, wild, common, siege | 953 | 502 | 745 | 574 |
| All four factions | 2,316 | 1,221 | 1,648: over the limit | 1,280 |

Vertices are 549 MB of all four and indices 100 MB, so the meshes weigh on the card too.

## Baking every delivery

`python3 tools/gc_artbake/trial.py SHARED OUT` writes a config for each faction's units, buildings, and walls and works, every pack under 90 MB:

- A delivery that replaces one of today's models takes its name, clips, moves and scale. The rest get names of their own: the model's name and its look, cut to the 24 bytes a name may have ("Stone W Battlements Lost").
- Units that would be longer or wider than their room in a block at today's scale are drawn by a height of their own (`HEIGHTS` in `trial.py`: the Gnawer, Burrowers and Butting Grub). `tools/gc_artbake/mine_stages.py` cuts the Shard Mine's being-built looks from its finished model.
- Collapse pieces that come as nodes of one file (`nodes`) become a model each, "Dojo Piece 1" and on, standing in its place in the building. A name is the building's first 15 letters and the number. Small parts are grouped with their neighbours, to 40 pieces at most.
- The corrected fight library clips (`FIXED.md` beside them) are used on the units they were made for.
- Models that share a skeleton must stay in one pack, as the Ember men do: their moves belong to the skeleton. Matched kills need not, since joining packs pairs them (`anim/halves`), so the baker only says which halves of a kill a pack lacks. Joining fails if the two halves differ in length or contact. A pack from before that table, as today's `models.pak` is, pairs only within itself: bake it again if one of its units is to share a kill with a unit in another pack.

The packs are not committed.

## The pack

`models/materials` ([`gc_assets::material`](../crates/gc_assets/src/material.rs)) is a table with one 12-byte record per material: its first block, side, seasons and flags (`CUTOUT`, `SHADED`, `GLASS`, `HALF_GLOW`). Its layers lie in `models/textures` in this order: albedo and team, normal with occlusion and roughness, emission with metalness, then the seasons it has, then glass. Every layer has the record's side and its mips down to one block, but for the emission layer of a `HALF_GLOW` material, which has half that side and one mip fewer (`MaterialRecord::layer_side`); it is never under 512. The table is left out of a pack whose materials are all three layers of 512, so packs from before it are unchanged, and `Models::material(n)` answers for both kinds. `ModelTables::append` joins them. One pack holds up to 255 materials, which is what a vertex's byte can name. Joined packs may hold more: a model whose materials no longer fit the byte has the rest of the number in its record (`ModelRecord::first_material`, 0 in every pack from before it).

## Shipping the packs beside the game

The packs are too big to build into the game: all four factions' 2.3 GB would pass the 2 GB a Windows program may have, and the Mac app would hold them twice. They lie beside it as compressed files, which it reads when it starts.

The art was first released on 26 December 2026. A build that lists art files (`assets/art.list`) draws the realistic look and has no older models in it; `GC_REAL=0` or `1` (a dev knob) says otherwise for one run. Putting files on the art release makes them public for good, which is Mario's decision.

### While art is being made

Put `.pak` files in `assets/revamp/` (git ignores it), or name another folder in `GRUBCRAFT_ART`. To try new packs, empty `assets/art.list` in your checkout (and don't commit that): the game then reads them as they are when it starts, with `GC_REAL=1` for the new look: no rebuild, nothing to compress.

### Releasing art

1. `gc_artbake --ship PACKS --out ART`.
2. `scripts/art-files.py publish ART --public` adds the files the release `art` lacks. By hand only; nothing in CI calls it. Never remove a file from that release: builds that are out there name it.
3. Commit `ART/art.list` as `assets/art.list`, with the packs' configs (`assets-src/revamp-packs/`).

From then on `scripts/art-files.py fetch` brings the files into `assets/art/` (git ignores it), checking each hash (on a Mac with Python from python.org, set `SSL_CERT_FILE=/etc/ssl/cert.pem` for it); CI keeps them in its cache (`.github/actions/art`). The bundle scripts put them in `Grubcraft.app/Contents/Resources/art` before signing, and in `Grubcraft/art` on Windows. A bundled game looks nowhere else, so its smoke run fails if a bundle lacks them.

### How it works

`gc_artbake --ship PACKS --out ART` compresses every pack of a folder with zstd and writes `art.list`, which has a line per file: the pack's name, both sizes and the file's SHA-256 ([`gc_assets::shipped`](../crates/gc_assets/src/shipped.rs)). `.pak` files stay as they are, so deleting that module and `ship.rs` undoes it.

Four packs do not join the soldiers and buildings (`gc_art::files::Apart`). With loose packs each has a folder of its own, and `--ship` looks in those too: `plants/scenery.pak` (trees, bushes, grass and rocks), `faction-ground/faction-ground.pak` (the ground of each faction's land) `effects/effects.pak` (the battle effects' picture sheets) and `portraits/portraits.png` with `portraits.txt` (the portraits of the new models and the names of their cells, which `--ship` makes one pack of; they are left out, and the log says so, if the names are not those of `assets/portraits.txt`). Only the realistic look loads the ground and the sheets, and both are let go once the GPU has them; below High the sheets are read again when they are first wanted. The village's houses, haystack, fence, stall and banners come in the wild packs, and `gc_game::models` copies them out with their maps, by their old scenery names, while each pack is in memory.

- **Why zstd and not xz**: xz is about a tenth smaller, but too slow to read at every start, so the game would unpack 2.3 GB at its first run and keep both. The packs' own bytes unpack from zstd in about 4 seconds on one thread, and the 16 MB frames let several share the work.
- **Knowing its art**: the program has the list compiled in and wants exactly those files. The size of each is checked at the start and each frame's checksum as it is unpacked; the SHA-256 only after a download or before a repair.
- **Memory**: `gc_art::files::each` unpacks one file at a time. A Mac's allocator keeps big freed blocks for the next that asks, and they count as the game's (1.6 GB after the models), so there the game maps blocks of 8 MB and more itself, and they go back when freed (`gc_platform::big_blocks`). The tables of all are joined first (`models::load_all`, about 650 MB for all four factions), without their maps, and their vertices are let go once the game's own tables are made from them.
- **A family at a time**: the models that wear the same maps are a family (`gc_assets::families`): a building with its stages, pieces and rubble, or a unit. The renderer (`gc_render/src/families.rs`) reads a family from its file when something of it is first wanted, on threads of its own, unpacking only the frames it lies in, and copies it to the GPU a few MB a frame. The game asks ahead (`gc_game/src/art_ahead.rs`): what stands on the map or is being made, what the sides near the camera could put down, and the small things every match has. A frame that has a figure of a family that isn't there yet waits for it, so nothing is left out, and the log says so (`a frame waited`). What the last match had and the new one has no use for goes when the new one starts; until then both are held, for the player may call the new match off and go back. Each art file stays open from its first reading, so an update that puts other files in its place while a match is played takes nothing from it.
- **Can't be read later**: a family that fails is tried twice more, on its own. If that fails too, its models are not drawn, the player is told to restart the game and the log names it (`art not drawn`, which fails `smoke-run.py`). The next match tries again.
- **Missing or damaged**: the log names the file (`art file off`, which fails `smoke-run.py`), the main menu says so and offers Fetch them, or says how many when there are more than three. Without a pack of soldiers or buildings no match starts: the main menu says why and greys every way into one, and `--battle` and its like open the menu instead. The ground, plants, effect sheets and portraits have a built-in stand-in, so a match still starts without those.
- **The older models**: the 502 models of `assets/models.pak` and `assets/buildings/*.pak` all have a newer one in the packs. The program neither holds nor reads them any more.
- **Updates**: a file's name has its hash, so an update fetches the names the install lacks and deletes those the new list has not ([docs/10](10-architecture.md), Updates). The split of models over packs should then stay as it is: `trial.py` moves models between packs when one is added, so commit the configs before the first release.
- **Installs from before**: they know only the whole zip, so that is still made under its old name: about 1.1 GB with all four factions, under GitHub's 2 GB.

## What the renderer leaves out

It draws all of this but a glow layer of half size (`HALF_GLOW`): the layer needs an array of the side below its material's. No pack has one, and one that did would be refused when the game starts (`gc_render::drawable`).
