# Choir buildings, towers and walls, high detail

Scripts that make every Choir building, tower and wall level for the graphics revamp: geometry, texture maps and checks.
Nothing here is wired into the game. Finished files go to the project's shared folder, `assets-src/revamp/choir/<model>/`.

- `fetch_scans.py`: downloads the material scans to `/tmp/scan`.
- `cx.py`: the shapes (cut crystals and blocks from half-spaces, swept and turned metal), stages, damage, falling pieces, atlas, glb.
- `cparts.py`: the Choir's shared parts (plinth, crystal clusters, lancets, bells, dishes, scaffolds).
- `paint.py`: the materials, baked shading, and the maps, `glass.png` included (red clearness, green thickness, blue inner light).
- `models/`: one file a model. `spire.py` also makes the Cathedral and Grand Organ, `towers.py` all six towers, `walls.py` the three wall levels.
- `build.py NAME...`: builds models into `/tmp/out`. `all.sh` builds and checks them all (`MODELS="spire siphon" ./all.sh` for some).
- `look.sh`, `lookwall.sh`, `render.py`: Blender check renders in `/tmp/look`. `check.sh NAME`: the project's model check.

Needs a Python with bpy, numpy, scipy, trimesh, embreex, pillow and numba (`/tmp/venv` here).

One set of maps serves every look and detail level of a model. Looks: finished, `_stage1..3`, `_damaged`, `_pieces` (one node a falling
chunk). Walls: `_run_b`, `_run_c`, `_half_run`, `_post`, `_end_post`, `_dropped` (no power), `_cracked`, `_battlements_lost`, `_partial_gap`,
`_breach`, all to the wall kit's rules (`assets-src/buildings/wall-kits.ron`). The Choir has no gates: its troops walk through its walls.

## Credits
Material scans from ambientCG.com, CC0: Ice001, Ice003, Marble016, Metal032, Rock035, Concrete034 (see `fetch_scans.py`). Shapes are original.

Bridge, dam, siege stair, stakes, barricade and mine are in `models/works.py`. `lookkit.sh MODEL` renders every look of a kit side by side; `deliver.sh MODEL...` checks a built model and copies it to the project's shared folder. The Choir has no gates: its troops walk through their own walls. The Glass Stair is five tiles wide, as the ramp kit is, so the footprint check is told to expect that (`check.sh`).

`models/water.py` holds the Crystal Levee and the Mirror Channel, to the layout all four factions share (`plans/bank-and-channel-layout.md` in the project's shared folder). Troops stand on a clear strip on the inside (-x) of the two higher walls: Glass Wall 1.50 high, middle at x -0.155; Singing Wall 2.025 high, middle at x -0.125. `_partial_gap` is the rules' Gap, a slot men on foot can squeeze through; `_breach` is a wall fully down.
