# 16 · Art Sourcing: Vetted Free Assets

Candidate free assets for the Ember Clans and the Brood, ready for M1 step 8 (real art). Companion to [09 · Art and Audio](09-art-and-audio.md#where-art-comes-from-practical).

**How this was vetted.** Pages were read on 2026-10-12 (licence lines, formats, contents). The same day, with open network access, the picks marked **downloaded** below were fetched and their licence lines re-read on the download pages (see the status table next). Animation clip names, rigs and poly counts in the tables are still what the pages say: nothing has been opened in Blender or put through `gc_bake` yet.

## Download status (2026-10-12)

Licence evidence, file lists and SHA-256 hashes are in [`assets-src/MANIFEST.md`](../assets-src/MANIFEST.md); who to credit is in [`CREDITS.md`](../CREDITS.md).

| Set | Status | Where it lives |
|---|---|---|
| Kenney Castle Kit, Fantasy Town Kit (GLB + textures) | Downloaded, CC0 confirmed by the pack's `License.txt` | In the repo, `assets-src/kenney/` |
| Kenney Impact Sounds, RPG Audio, Interface Sounds | Downloaded, CC0 confirmed | In the repo, `assets-src/kenney/` |
| Battle-cry voices (OpenGameArt.org, 2026-10-16): Male Adventurer RPG voices, Zombie / Skeleton / Monster Voice Effects, Ghost Moans, Undead Moans, 80 CC0 creature SFX, Insect or alien scream, Chant, Bell dings (all CC0) and Battlecry by spookymodem (**CC-BY 3.0, credit required**) | Downloaded, licence lines read on each page | In the repo, `assets-src/voices/` (only the files the cries use) |
| Kenney Nature Kit | Downloaded, CC0 confirmed | Shared project folder only (10 MB, not needed yet) |
| Samurai (null-painter-error), Spider (PantherOne) | Downloaded, **CC-BY, credit required** | In the repo, `assets-src/cc-by/` |
| Ant (mujtaba-io), Alien Bug (CDmir) | Downloaded, CC0 | In the repo, `assets-src/cc0/` |
| Quaternius: Ultimate Monsters, Ultimate Modular Men, Easy Enemy, RPG Characters | Downloaded, pack pages say CC0 | **Shared project folder only**, never the repo (rule below) |
| Quaternius Universal Animation Library 1 and 2, the free Standard files (2026-10-24, for the fight library of [33](33-animation-engine.md)) | Downloaded; the itch.io pages and the License.txt in each download say CC0 1.0 | **Shared project folder only** (`quaternius/universal-animation-library/`), like every Quaternius pack |
| ambientCG Ground 054, Grass 001, Rock 035 (1K JPG) | Downloaded, CC0 | Shared project folder only (29 MB of PBR maps; the bake will keep a subset) |
| Beetle Golem | **Not downloaded**: CC-BY-**SA** 3.0. Share-alike could pull the game's own models under SA, which is more than a credit | Still rejected |
| Poly Pizza models, KayKit | Not downloaded: Poly Pizza blocks the container (403), KayKit needs an itch.io click-through. Not needed for the first import test | Open |
| The Ultra ground kits (2026-11-29): ambientCG Gravel 041, Ground 069, Ground 109, Scattered Leaves 009, Snow 010A; Poly Haven `leafy_grass`, `forest_ground_04`, `brown_mud_leaves_01`, `aerial_grass_rock`, `dense_sand` (1K JPG) | Downloaded by `tools/ground_textures/fetch.py`, CC0 confirmed on each page | Shared project folder only; the baked `assets/terrain-ultra.pak` is in the repo. Licence lines, URLs and hashes: `assets-src/MANIFEST.md` |

The "shared project folder" is the project's `assets-src/` folder outside the repo.

## Findings in one paragraph

Free CC0 art gets us **placeholder-grade fantasy soldiers, monsters, castles, terrain textures and sounds** right away. It does **not** get us a rigged samurai, Japanese buildings, banners, or a convincing hive: no CC0 3D versions were found. Those become the first "custom" models (see [14 · Decisions Needed](14-decisions-needed.md)), or we reskin CC0 bases through the palette system, which is already the plan (flat colour via palette rows makes a fantasy knight read as an armoured ashigaru with a new helmet and a banner).

## Licence rules we follow

- **CC0** (Kenney, KayKit, Poly Haven, ambientCG, OpenGameArt items marked CC0): no credit needed, usable commercially, can be modified and shipped inside the game.
- **CC-BY** (credit the author): accepted since Mario's decision on 2026-10-12, as long as the game has a credits screen and the author is listed in [`CREDITS.md`](../CREDITS.md).
- **Never accept** CC-BY-SA, "free for personal use", non-commercial, or pages with no licence line, even if the model is perfect.
- **Quaternius caveat.** Each Quaternius pack page says CC0, but quaternius.com/license.html now describes a "Quaternius Asset License v1.0" (updated 2026-08-28) that allows free commercial use without credit but **forbids redistributing the raw assets**. Newer packs (for example the Bestiary kit) are explicitly under it; older packs say CC0 on their own page. Either way, shipping them inside a game is fine. The only real difference is that we must not publish the raw files by themselves. **Rule: the repo keeps only the baked game pack and a manifest, never the raw Quaternius files.** This also holds for the Universal Animation Library and for Mixamo (see below). The Universal Animation Library's own download (v3.0, 2026-06-16) carries a CC0 1.0 License.txt; its raw files stay in the shared folder anyway.

## Ember Clans (samurai)

| Need | Candidate | Source / licence | Notes |
|---|---|---|---|
| Ashigaru, samurai bodies (rigged, animated) | **Ninja** | [Poly Pizza, Quaternius](https://poly.pizza/m/mCNoqcqpvC), CC0 | Closest to Japanese. Tagged animated; rig unconfirmed |
| | **Lowpoly Animated Knight** | [OpenGameArt, Quaternius](https://opengameart.org/content/lowpoly-animated-knight), CC0 | Confirmed rig with idle, walk, run, roll, death. Reskin via palette |
| | **LowPoly RPG Characters** (6) | [OpenGameArt](https://opengameart.org/content/lowpoly-rpg-characters) / [Quaternius](https://quaternius.com/packs/rpgcharacters.html), CC0 | FBX, OBJ, Blend, glTF |
| | **Ultimate Modular Men** (11 characters, swappable parts, 24 animations) | [Quaternius](https://quaternius.com/packs/ultimatemodularcharacters.html), CC0 | Best bet for many unit types from shared parts (helmets, armour, weapons). glTF |
| | **Ultimate Animated Characters** (50+) | [Quaternius](https://quaternius.com/packs/ultimatedanimatedcharacter.html), CC0 | FBX, OBJ, Blend |
| | **KayKit Adventurers** | [itch.io](https://kaylousberg.itch.io/kaykit-adventurers), CC0 | Free tier has 5 characters with accessories; 75 animations in the Source tier. FBX, glTF |
| | Warrior | [Poly Pizza, mastjie](https://poly.pizza/m/Z6ZUtm6kc1), CC0 | Rig unconfirmed |
| Monk (Onmyōji hero stand-in) | Monk | [Poly Pizza, Quaternius](https://poly.pizza/m/P5FzFYgG5z), CC0 | |
| Weapons (yari, katana, bow) | Modular Weapons Pack | [Quaternius](https://quaternius.com/packs/medievalweapons.html), pack page label unverified | Check licence line at download |
| Torii gate | Torii Gate | [Poly Pizza, Quaternius](https://poly.pizza/m/7SyXZ62xR5), CC0 | Static; the only Japanese 3D piece found |
| Castle, walls, towers, village | **Castle Kit** (75) | [Kenney](https://kenney.nl/assets/castle-kit), CC0 | Western shapes; layered roofs and banners must be modelled on top |
| | **Fantasy Town Kit** (160) | [Kenney](https://kenney.nl/assets/fantasy-town-kit), CC0 | Houses, walls, props |
| | Retro Medieval Kit | [Kenney](https://kenney.nl/assets/retro-medieval-kit), CC0 | Download link missing from page |
| | Medieval Village, Modular Medieval Buildings | Quaternius (`medievalvillage`, `modularmedievalbuildings`) | Licence line to confirm |
| Siege (ram, rocket cart) | Not found | | Build from props in the kits above |
| Banners (sashimono), kite | Not found | | Simple quads; model ourselves |

## The Brood (insects)

| Need | Candidate | Source / licence | Notes |
|---|---|---|---|
| Skitterlings, Chitin Guard bodies (superseded 2026-10-17: the whole Brood roster is made for Grubcraft, see [23](24-brood-models.md)) | **Ant (rigged, animated)** | [OpenGameArt, mujtabaio](https://opengameart.org/content/ant-3d-model-rigging-animated-low-poly-ish), CC0 | Only confirmed CC0 insect. `.blend` only, walk clip listed |
| Monsters, Colossus Maw, Reclaimer stand-ins (superseded 2026-10-17, see [23](24-brood-models.md)) | **Ultimate Monsters** (50, animated) | [Quaternius](https://quaternius.com/packs/ultimatemonsters.html), CC0 | Index tags mention bee and demon; contents to be checked |
| | Easy Enemy Pack (5) | [Quaternius](https://quaternius.com/packs/easyenemy.html), CC0 | Index tags mention bee, wasp, spider; unconfirmed |
| | Cute Animated Monsters (21) | [Quaternius](https://quaternius.com/packs/cutemonsters.html), CC0 | Tone is too cute for the Brood, maybe for Gnawers |
| | Animated Monster Pack (4) | [Quaternius](https://quaternius.com/packs/animatedmonster.html), CC0 | |
| Hive, Pustule, cocoon, veins | Not found | | Procedural: ovoid blobs plus the vein decals from [09](09-art-and-audio.md). Cheapest to build ourselves |
| Moths, Mantid Reapers, Shellbacks | Not found | | Modelled ourselves in Blender (done 2026-10-17, see [23](24-brood-models.md)) |

## Shared: terrain, sky, sound

| Need | Candidate | Licence | Notes |
|---|---|---|---|
| Soil, ground | ambientCG Ground 054; Poly Haven `forest_ground_04` | CC0 | 1K to 8K JPG/PNG. The Standard presets ship 512 px PNGs of Grass 001 and Ground 054; the Ultra pack ships 1,024 px BC7 (below) |
| Grass | ambientCG Grass 001 | CC0 | |
| Rock | ambientCG Rock 035; Poly Haven `aerial_grass_rock` | CC0 | Rock 035 is the terrain rock; `aerial_grass_rock` is the Ultra moss |
| Hide, bone, bog, rice paddy | Not yet picked | CC0 | Search ambientCG for Leather, Bone, Peat/Mud, Clay and check each licence line |
| Sky lighting | Poly Haven HDRIs | CC0 | |
| Trees, rocks, foliage | Kenney Nature Kit (330) | CC0 | Quaternius Stylized Nature MegaKit as alternative |
| Impact, weapon, footstep sounds | Kenney Impact Sounds (130), RPG Audio (50) | CC0 | Pages show `.ogg` only; WAV unconfirmed |
| Battle cries (voices) | OpenGameArt.org: Voice Clip Pack - Male Adventurer RPG, Battlecry, Zombie / Skeleton / Monster Voice Effects, Ghost Moans, Undead Moans, 80 CC0 creature SFX, Insect or alien scream, Chant, Bell dings | CC0; Battlecry CC-BY 3.0 | In the game since 2026-10-17, layered by `tools/gc_sfx`; sources in [`assets/audio/README.md`](../assets/audio/README.md) |
| UI sounds | Kenney Interface Sounds (100) | CC0 | |
| Music | Not found | | Needs a separate pass (see [09](09-art-and-audio.md#audio-sourcing)) |

### The Ultra rock and bark (2026-12-01)

Seven more CC0 kits, 1K JPG maps, baked to BC7 into `assets/scenery-ultra.pak` ([31](31-surface-detail.md#ultra-textures-stage-3-2026-12-01)); licence lines, URLs and hashes are in `assets-src/MANIFEST.md` and every set is in `CREDITS.md`.

| Material | Set | Why this one |
|---|---|---|
| slate | ambientCG Rock 050 | Dark grey slate for the Highland and high ground |
| strata | ambientCG Rock 051 | Grey stone with lichen strata: the meadow's outcrops |
| sandstone | Poly Haven `rock_face_03` | Warm brown cracked stone for the Waste |
| mossrock | ambientCG Rock 053 | Rust and moss on grey stone, for the forest and the fen |
| oak | Poly Haven `bark_brown_02` | Furrowed bark with moss on its low side |
| pine | Poly Haven `pine_bark` | Reddish plated bark for conifers |
| moss-grown bark | ambientCG Bark 016 | Bark grown over with moss, on some trees of each kind |

Looked at and left out: ambientCG Rock 063 (not square) and Bark 012 (plain yellow-brown).

### The Ultra building and unit detail (2026-12-01)

Ten CC0 sets, one per surface class that has a real set, 1K JPG maps, prepared by `tools/ground_textures/prepare_detail_ultra.py` into the 512 px layers of `assets/detail-ultra.pak` ([31](31-surface-detail.md#ultra-textures-stage-4-2026-12-01)); licence lines, URLs and hashes are in `assets-src/MANIFEST.md` and every set is in `CREDITS.md`. All ten are ambientCG (CC0 confirmed on each asset's page).

| Class | Set | Why this one |
|---|---|---|
| stone | Bricks 096 | Cut stone blocks that read as masonry at a tile's width |
| brick | Bricks 105 | Red courses, 32 to a repeat so the bond stays whole under the course jitter |
| wood, planks | Wood 060, Planks 039 | Grain, and boards with their joints |
| plaster | Plaster 007 | Cracks and stains, the wall detail that shows most |
| tile | Roofing Tiles 014B | Real tiles, where Standard shows a brick grid |
| cloth | Fabric 030 | Woven, repeated four times so the weave is fine |
| leather | Leather 030 | Repeated twice |
| iron, bronze | Metal 064, Metal 017 | Worn metal; the bronze one is weak (below) |

Bone, chitin, organic, crystal and earth have no CC0 set that fits, so `scripts/gen_detail.py --ultra` regenerates the Standard classes at 512 px (seed retries for the seam check). The source images stay in the shared folder, never the repository.

### The Ultra ground (2026-11-29)

Thirteen CC0 kits, one per material, all from ambientCG and Poly Haven, 1K JPG maps, baked to BC7 (`assets/terrain-ultra.pak`, [31](31-surface-detail.md)). Every licence line was read on the asset's own page and is recorded, with the URL and the file hashes, in `assets-src/MANIFEST.md`; every set is in `CREDITS.md`, which drives the in-game credits.

| Material | Set | Why this one |
|---|---|---|
| grass, soil | ambientCG Grass 001, Ground 054 | The same kits the Standard presets use, so the land keeps its colour on every preset |
| meadow | Poly Haven `leafy_grass` | Dry and green blades over leaf litter: the lawn's patches and a dry season |
| forest soil | Poly Haven `forest_ground_04` | Dark earth with twigs and stones under the trees |
| litter | ambientCG Scattered Leaves 009 | Autumn and the forest fringe |
| mud | Poly Haven `brown_mud_leaves_01` | Wet earth with leaves, for soaked ground and the mud habitat |
| gravel | ambientCG Gravel 041 | Stony ridges and the gravel habitat |
| highland earth | ambientCG Ground 109 | Dry bare ground |
| moss | Poly Haven `aerial_grass_rock` | Moss and bog (given a gain to sit with the other greens) |
| sand | Poly Haven `dense_sand` | Shores and the ripple habitat; chosen over ambientCG Ground 080 and the Poly Haven coast sands because it has no pits or specks to read as craters at this size |
| snow | ambientCG Snow 010A | Snow cover |
| worn path | ambientCG Ground 069 | Trodden tracks (Ground 081 is 1,024 by 512, so not used) |
| rock | ambientCG Rock 035 | The terrain rock, now at 1,024 px with its height |

The source JPG and PNG files stay in the shared folder, never the repository.

## Animation

- Clips come bundled with the character packs above (idle, walk, run, attack, death in the best cases). The pipeline needs idle, walk, run, 2 attacks, hit, 2 deaths, rout-run and cheer per unit type (see [09](09-art-and-audio.md#animation)); expect to fill gaps by retargeting.
- **Quaternius Universal Animation Library** is a good retarget source but is under the Quaternius licence, not CC0 (repo rule above applies).
- **Mixamo** (Adobe) allows royalty-free use in games, but not redistributing the raw files, and it is a download-only service with an Adobe login. Usable as a source for baked clips; keep raw FBX out of the repo.

## Rejected

| Asset | Why |
|---|---|
| Beetle Golem [Animated] | CC-BY-SA 3.0 |
| Pagoda (Poly by Google), Torii (Hattie Stroud), Shrine (Aidan K McLaughlin) | CC-BY 3.0: now allowed, not yet downloaded (Poly Pizza is blocked); fetch when needed |
| Ant on itch.io (GameIdea Studio), Rigged Alien, Alien Hive | No licence named |
| Moth-ify Me! | Non-commercial, credit required |
| Poly Pizza / Sketchfab bulk searches | Licence varies per model; accept only after reading each model page |
| Synty, CGTrader, Fab, TurboSquid packs | Paid or proprietary |

## What to do next

1. ~~Download and verify~~ Done for most picks (table above). Original note: on a machine with open network access (Mario's Mac, or a cloud environment that allows `quaternius.com`, `kenney.nl`, `poly.pizza`, `opengameart.org`, `ambientcg.com`, `polyhaven.com`, `kaylousberg.itch.io`). Record file hashes and the licence line in an `assets-src/MANIFEST.md`.
2. ~~Import test~~ Done in M1 step 8, and further: `tools/gc_artbake` bakes five CC0 models (four Quaternius, one CDmir) as stand-ins for every unit type. Picking the real faction kits is still open.
3. **Commission or model** the gaps: samurai kit parts (kabuto helmet, armour, sashimono banner), Japanese roofs, hive and cocoon pieces, siege carts.
4. ~~Decision for Mario: credits screen for CC-BY art~~ Decided 2026-10-12: yes. The samurai and spider are downloaded. The in-game credits screen (`C`) shows `CREDITS.md`, a page at a time (`C` turns the page), built in M1 step 8.
