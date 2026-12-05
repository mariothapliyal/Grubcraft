# 49 · The siege kit's models

The fifteen 3D models of Siege's kit ([48](48-siege.md), "The siege kit" and stage 3): a ram, a siege tower, a wall-breaker and a siege-ramp kit for each faction, with the Ember Clans' Battering Ram standing in as their ram. Mario approved the Siege plan on 2026-12-05 (1:12 am NZDT) and asked for it to be built "really damn good". All the modelling is by Sonnet 5.5 alone, one modeller a faction (the 3D modelling rule).

**Built so far:** all fifteen models are built, baked into two packs and checked by the clearance test (2026-12-05). The eleven unit models dress the siege kit's units since stage 3a (each unit by its own name, `data/rosters/*.ron`, `siege_kit:`). The ramp kits draw the siege ramps since stage 3b ([48](48-siege.md), "As built (stage 3b)"); the tower looks and the chunks wait for tower building. `--showroom NAME` stands any of them in a row for a look (names as in the tables below).

## What is in the kit

| Piece | Ember Clans | Carrion Concord | Shard Choir | Brood |
|---|---|---|---|---|
| Ram | *Battering Ram (exists)* | Coffin Ram | Resonance Spike | Butting Grub |
| Siege tower | Seiro | Bone Belfry | Phase Arch | Climbing Hulk |
| Wall-breaker | Ishibiya | Corpse Flinger | Shatter Harp | Spitting Gorge |
| Siege ramp kit | Earth Ramp | Bone Ramp | Glass Stair | Resin Ramp |

### The units (11 skinned, animated models)

Made like the rest of the rosters (docs/22 to 24): built from code in Blender, baked to one skinned glb with one material and five maps (albedo, team, normal, ORM, emissive; 512 px in the game), four levels of detail cut by `gc_artbake` to 20,000 / 7,000 / 2,400 / 800 triangles. Heights follow the roster rule (1.6 × the model's height ÷ 2.64) so they sit at the soldiers' scale: a tile is 1.65 m of model. **Brood models are not drawn at the Brood roster's usual 1.5×:** a siege tower has to meet a wall whose height is fixed, so the Climbing Hulk and the rest keep the true scale.

| Model | Look | Triangles | Bones | Height (tiles) | Notes |
|---|---|---|---|---|---|
| **Coffin Ram** | Roof of overlapping black-lacquer coffin lids on a chain-slung beam with a verdigris-bronze seal-head, skeleton crew's legs below, mint ghost lanterns | 13,989 | 20 | 1.94 | Wheels, beam, lanterns on bones |
| **Resonance Spike** | A frosted-glass spike in a pewter cradle of tuning-fork frames, hovering, under a roof of floating shards; rings when it strikes | 3,042 | 9 | 1.67 | Has `Attack2` |
| **Butting Grub** | Fat armoured larva with a chitin-plate roof and a horned head it butts with | 8,122 | 36 | 1.56 | 6 legs |
| **Seiro** | Lashed pale-timber well-frame on four wheels, hide-covered fighting platform, team war curtains with the clan mon, nobori, a rope-hung gangway | 13,434 | 37 | 4.49 | Attack = dock |
| **Bone Belfry** | Femur-and-iron tower with ledger planks, tally marks, a bronze bell, a coffin-lid boarding leaf and two unfolding wings | 17,654 | 15 | 4.45 | Attack = dock |
| **Phase Arch** | A faceted glass arch on a floating pewter base, a shimmering opening and a glowing landing platform; **no bridge** | 3,383 | 13 | 4.22 | Attack = the arch lights and phases |
| **Climbing Hulk** | A huge living beast carrying a resin-and-chitin platform, forelegs that grip the wall and a ramp that unrolls from its back | 9,904 | 41 | 4.49 | Attack = 72-frame dock |
| **Ishibiya** | Timber stone-thrower worked by a crew hauling ropes, with a sling and a boulder, team banner, forge glow | 10,977 | 44 | 2.77 | Crew walk backwards while hauling |
| **Corpse Flinger** | Counterweight engine with a coffin of stones, chains, padlocks and a sling holding a shrouded corpse (hidden and regrown by bone scale keys in Attack) | 14,278 | 10 | 2.77 | |
| **Shatter Harp** | A pewter harp with glass strings on a floating base; Attack plucks them and a cyan wave leaves | 2,540 | 20 | 2.45 | Has `Attack2` |
| **Spitting Gorge** | A bloated acid-spitting creature, throat sac and gullet nozzle on six legs; Attack swells the sac and spits acid | 9,480 | 42 | 2.72 | |

Clips on every unit: Idle, Walk, Run, Attack, Hit, Die, Cheer (`models.ron` maps them; some are named `Death`, `Ram_Die`, `Bb_Die` or `Fl_Die` in the glb). The Choir's models have fewer triangles than the others on purpose: their glass reads clean at a distance.

**Sizes.** Every unit passes a gate (2.84 tiles open) and a three-tile breach: the widest is a tower at about 2.45 tiles across. Every tower stands at least 4.2 tiles high, above a level-3 wall's end posts (2.9) with its platform at 2.5 or more. A docked boarding bridge is 4 tiles wide (6.6 m of model) at the wall end; it folds inside the body's width while the tower marches.

### Assembly looks and chunks (the towers, 8 static models each)

- **Assembly looks** `<Tower> #1`, `#2`, `#3` and `<Tower> Whole`, static, one atlas, a 3 × 3 tile look: the tower being put together at camp, in the faction's own scaffolding (Ember raw pole frame lashed with rope, Concord bone-and-iron frame with ledger planks and coffins, Choir a floating lattice of guide rods with half-grown shards, Brood an egg mound, then ribs in a membrane, then a hardening shell). `#1` is 0 to 33%, `#2` 33 to 66%, `#3` 66 to 99% put together. The finished look is `Whole`. At most 6,000 triangles each.
- **Chunks** `<Tower> Chunk 1` to `Chunk 4`, static, one atlas, each with its origin at its own centre so the game can scatter and spin them: 1 the top (platform, roof, bridge), 2 and 3 the two side frames, 4 the base with its wheels (or the Brood and Choir equivalents: carapace plates and limbs, shard clusters and arch segments). Flat cut faces over a dark splintered or fractured inside. At most 3,500 triangles each.

### The ramp kits (11 static pieces each)

Pattern: the timber bridge kit (docs/26, "Look (2026-10-31): the timber kit"). 1 tile = 1 unit and the pieces are modelled flat; the game tilts each piece to the slope the map already carries. A deck tile is **5 wide by 1 deep** (x −2.5 to +2.5, running along +y up the slope), its top at z = 0.30, 0.18 thick; anything below z = 0.12 is support that may hang down to −0.6.

| Piece | Use |
|---|---|
| `Deck A`, `Deck B` | Finished tile, two variants |
| `Deck Broken` | Below half hit points |
| `Deck Burnt` | Charred; the Glass Stair's is `Deck Cracked` and the Resin Ramp's `Deck Withered` |
| `Footing`, `Frame` | Looks 1 and 2 of a tile going up (stakes and fascines, sleepers and joists, bone ribs, glass lattice, chitin ribs) |
| `Kerb`, `Kerb Post` | The edges, standing at x = +2.56 (the other side is the same piece turned half a turn); post tops carry team colour |
| `Foot` | The toe where the ramp leaves flat ground: 5 × 2 with a lip a barricade can stand on |
| `Head` | The top, where the ramp meets the cliff top and the wall: 5 × 1.5 |
| `Buttress` | Props the underside on a steep step; repeats across the deck |

Two atlases per kit (a `deck` set and an edge/works set), deck tiles at most 2,500 triangles, other pieces at most 1,500. A finished tile opens its tile for walking. In the game (`crates/gc_game/src/ramp_kit.rs`, since stage 3b) each row of a ramp shows one 5-wide piece on its middle tile, pitched to the slope under it and let down 0.30 so the deck's face is the drawn ground: `Footing` while any tile of the row is under half built, then `Frame`, then `Deck A` or `Deck B` (by a hash of the tile), `Deck Broken` below half hit points and the burnt piece below a fifth; `Kerb` on both sides of finished rows, a `Kerb Post` every second row, `Foot` behind the foot row and `Head` ahead of the top row once those rows are finished. `Buttress` is not used yet.

## The clearance check

`gc_game::clearance::the_siege_kit_fits_its_passages` (runs with the ordinary tests, docs/40) holds the kit to the passages it must use, in the units of the baked models:

- Every unit is at most 2.84 − 2 × 0.1 tiles across (a gate's doorway with the usual margin), so engines go through gates and breaches.
- Every tower stands at least 3.3 tiles high.
- Every tower look, the Whole and every chunk stays inside a 3 × 3 tile footprint (a tower is an ordinary one-model regiment trained at the main building, so this only bounds how the looks and chunks are drawn): the Whole and the chunks reach at most 0.45 tile past each edge and the looks going up, with their scaffolding and camp clutter, at most 0.6 (the rules for buildings, docs/21). The Siege rules set the tower's file spacing (3 tiles) and a docked front of 4 abreast, matching the 4-tile boarding bridge.
- Every finished ramp deck's face over its middle is at 0.30 (+0.1 or −0.15, for grooves between plates), no deck stands higher than that, and its free width, at the walking band above it, takes the widest walking body plus margins and a column three abreast (docs/48: "a column three abreast or a monster").
- A kerb on each side of the lane still leaves room for what the ramp is for (a column three abreast and the widest body); the pieces' own authored edges are x = ±2.5.
- Every name in the kit exists in the model pack, and `building_models_dress_buildings` counts the looks, chunks and ramp pieces as kit pieces (they dress no building).

When the Siege rules add the units to `data/`, the same check should read their `file_spacing` against the models.

## Where things live

- **Pack configs:** `assets-src/buildings/siege-kit.ron` and `siege-ramps.ron`, generated from the modellers' deliveries by `design/siege-kit/gen_ron.py`; packs `assets/buildings/siege-kit.pak` (33 MB) and `siege-ramps.pak` (12 MB), joined into the model pack by the build script like every `assets/buildings/*.pak`. A separate pack, because the soldier pack is near GitHub's 100 MB file limit.
- **Game-ready files:** the project's shared folder, `assets-src/grubcraft/siege/<faction>/<slug>/` (glb, five maps and a `facts.json` for each).
- **Sources, scripts, Blender files and review renders:** `design/siege-kit/<faction>/` (`source/`, `blends/`, `review/`, `STATUS.md`); the brief is `design/siege-kit/BRIEF.md`. Unit models use each faction's roster toolchain (docs/22 to 24); the looks, chunks and ramp kits use the building and bridge-kit pipelines (docs/21).
- **Names:** `gc_game::siege_kit` (test-only until the rules use the kit) lists the kit's names by faction.

## Open points

- **The rules name these models.** Which unit a model dresses, its footprint and its dock/throw timing are the Siege thread's (docs/48 stage 3); the models assume docking reaches a wall about 3.5 m up (2.1 tiles at level 3) and a boarding front of 4 tiles.
- **Docked width is not measured by the test** (it reads the rest pose); the modellers rendered the docked pose in each tower's review images (`design/siege-kit/<faction>/review/`).
- The Corpse Flinger's corpse is hidden and regrown with bone scale keys, which relies on the renderer honouring scale channels (the Ember models already use them).
- The Concord's Deck Burnt reaches 0.05 tile past the deck edge along the ramp.
