# Brood buildings, walls, gates and towers (revamp)

Every model is a Python script that writes closed formula surfaces, four detail levels and one set of maps.
`src/export_all.sh OUT` builds all of them (needs Python with bpy, numpy, scipy, pillow, trimesh, embreex, rectpack).

- `creature_kit.py`: the Brood shell, flesh and horn materials, copied from the Chitin Guard thread.
- `structure_kit.py`: looks, detail levels, broken edges, collapse pieces, writer. `brood_parts.py`: shared parts.
- `hatchery_pit.py`, `hive.py`, `halls.py`, `towers.py`, `walls.py`, `gates.py`: the models.
- `render_check.py`, `look.sh`, `sheet.py`: Blender check renders (not the game).

Files a model: `NAME_lod0..3.glb` (finished), `_stage1..3`, `_damaged`, `_rubble`, `_piece1..10` (standing in place,
for the collapse). Upgrades have only stage 3. Walls: plain name, `_run_b`, `_run_c`, `_half_run`, `_post`, `_end_post`,
`_cracked`, `_tips_lost`, `_partial_gap`, `_breach`; the outside faces +x and the wall line runs along z.
Gates add `_leaf` (hinge at the origin; `leaf_hinge_x` is in facts.json). Men stand on level 2 walls at 1.57,
level 3 at 2.02 and on the Chitin Maw at 2.00.

`src/earthworks.py`: Spoil Bank and Gnawed Ditch, to the layout all factions share (one straight piece a tile, turned and
stretched along the line, open ends at -z and +z). Bank: plain, `_b`, `_end`, `_corner`, `_tee`, `_cross`, `_lone`, crest .50.
Ditch: the same less `_b`, plus `_side` (wall on -x only) and `_middle` for lines side by side, each again with `-full`
(the full straight is `_full`), `_causeway` and `_causeway-side` (deck .03). The bed is at -.50, so the ground must be cut
within .60 of the middle line.  Wide ditches close with `_side-end`, `_side-end-b` (its mirror) and `_middle-end`, also with `-full`. `src/scene_lines.py` renders joined lines. Triangles 3000, 1000, 330, 140 a piece.
