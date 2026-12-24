# Fortifications, realistic set

Ember Clans walls, gates and towers, made by script: every state, four detail levels and the texture maps. They are
the standard the other factions' walls copy. **Not wired into the game yet**; finished files are in
`/mnt/project-files/assets-src/revamp/ember/<set>/`.

## Run

    pip install bpy numpy scipy pillow
    bash src/fetch_scans.sh                          # ambientCG CC0 scans into /tmp/scan
    python3 src/build.py SET [SIZE] [SAMPLES]        # OUT=dir, COUNT=1 only counts triangles, ONLY="Name,Name" a quick look
    python3 src/render.py OUT.png W H SPP CAM TARGET LENS dir/slug@level:x,y,z,turn ...     # Blender render, not the game
    python3 src/doorway.py DIR                       # clear width and headroom of every gate state and level

The delivery check wants each set's own triangle counts, given as the plain piece's:

    check-model DIR --triangles 2084,1000,166,82      # palisade; stone_wall 1104,496,118,68; castle_wall 2150,967,184,48;
                                                      # gate 4056,1825,778,130; yagura_gatehouse 11202,5000,2342,330

It then still notes posts and damage pieces that weigh more than the plain run; anything about see-through faces is a real
fault. For a quick trial of the check, bake at size 64 with 1 sample into another folder: `OUT=/tmp/q build.py SET 64 1`.

Sets: `palisade stone_wall castle_wall gate yagura_gatehouse watchtower ballista_yagura horoku_tower
fire_arrow_watchtower great_ballista_yagura great_horoku_tower`. A 4K set bakes in 3 to 5 minutes on 4 cores.

## Conventions

- **1 unit = 1 tile**, as the wall kit has it. Y up, ground at y = 0. Everything solid goes 0.3 to 0.5 below ground, so
  tiles stepped up a slope never show a gap.
- Walls run along z, their front (outside) is +x. A gate's passage runs along x. A tower's front and aim is +z.
- A run is exactly one tile, -0.5 to 0.5. Stones and planks at a joint interlock whichever runs meet.
- One texture set per folder, shared by all its pieces. `team.png` marks what takes the side's colour.
- Collapse chunks (`_piece1`...) keep the whole model's origin: put them where the model stood, then let them fall.
- Wreckage stays inside the piece's footprint.

## The pieces

| Set | Runs | Joints and ends | Damage |
|---|---|---|---|
| palisade | plain, B, C (team cloth), half | post, end post, brace | cracked, tips lost, partial gap, breach, burnt |
| stone_wall | plain, B, C (cloth), half | post, end post, broken post | cracked, battlements lost, partial gap, breach |
| castle_wall | plain, B, C (cloth), half | post, turret, broken post | cracked, battlements lost, partial gap, breach |
| gate, yagura_gatehouse | whole | leaf, broken leaf | damaged, battlements lost, partial gap, breach |
| towers | whole | | damaged, battlements lost (top shot away), breach (brought down) |

Building stages: palisade and its half run 1 to 3, gate 1 to 3, gatehouse 3, first-level towers 1 to 3, second-level towers 3.
Half runs fill a diagonal, where a line of whole runs does not come out even. A post's foot fills the wedge behind a bend.
Posts are for bends, height steps, ends and about every sixth tile, not every joint.
`facts.json` in each folder has triangle counts, size, floor, deck and hinge positions.

## Real use

- **Gate:** clear way 2.84 tiles between the jambs, on every state and level, for the 2.7-tile Broodmother Bulk; the
  threshold is 0.04 high so feet do not sink. Lintel 2.28. Leaves are 1.465 long, hinge at x = -0.31, and open flat against
  the passage sides; the rear props stand clear of them. The rubble of a breached gate stays off the way through.
- **Gatehouse:** same width; the deck stays at 2.0, so the headroom under it stays about 1.8, as today. Leaves hinge at
  x = -0.49. The parapet is at most 0.35 above the deck so archers shoot over it; men pass under the turret roofs.
- **Stone wall:** the walk is at 0.82, x -0.66 to -0.02. **Castle wall:** the walk is at 2.00, level with the gatehouse deck,
  ridge 2.65. The game puts men on the wall's top today; it needs a walk height per wall.
- **Towers:** decks at 3.30 (Watchtower), 3.30 and 4.55 (Fire-Arrow), 3.50 (Ballista), 3.05 (Horoku). The ballista and
  trebuchet fronts are open; the engines are modelled loaded and still.

## The kit

- `geom.py` `Piece`: collects game geometry and a dense source together. **Damage is one function**, `top(x, y)`, the height
  the thing still stands to; every part cuts itself there with a splintered or ragged end.
- `parts.py`: faces, piers, paving, tiled copings, hip roofs, banners, lanterns, spill. Any faction can use them.
- `mats.py`: materials from scans plus wear, moss, dirt and char. `bake.py`: unwrap, bake, detail levels, glb.
- `ember_walls.py`, `ember_gates.py`, `ember_towers.py`: the Ember pieces.

Worth knowing: join the dense source into one object before baking (Blender renders again per object). The game does not
draw the backs of faces, so close every rope ring and stone. Stretch wood grain, or it turns to speckle at 4K a set.

## Credits

Scans from [ambientCG](https://ambientcg.com) (CC0): Rock030, Concrete034, Plaster007, Wood051, Wood060, Metal038, Metal046B,
Rope001, Fabric030, Ground048, Moss002. Everything else is original.
