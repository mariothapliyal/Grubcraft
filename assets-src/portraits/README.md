# Portraits from the revamped models

`portraits.py` renders every unit, hero and building the game's atlas lists, in Blender's Cycles, from the finished models in
`/mnt/project-files/assets-src/revamp/` (set `REVAMP` to read elsewhere). Needs Python with bpy, numpy and pillow.

    python portraits.py OUT                 # everything that has a model
    python portraits.py OUT --new           # only names with no portrait, or whose model is newer: run this as late models land
    python portraits.py OUT --only "Dojo"   # one again
    python portraits.py OUT --part 0/3      # a third of the work, to run side by side
    python portraits.py OUT --sheet         # atlases in the game's cell order, and atlas/missing.txt

From `tools/gc_artbake/src/portraits`: names and order (`names.txt` is `assets/portraits.txt`), 96 px cells, turn and tilt,
head-and-shoulders or whole, the closer framings, the warm grey team cloth, the washes of the creeps and hirelings, and the
upgrade pips. Different on purpose: foundations below the ground are hidden, walls, stakes, bridges, dams and ramps are put
together from the new kits, and whole subjects stand on a patch of ground.

In `OUT/<faction>/` (creeps and hirelings in `wild/`): `<Name>.png` 96 px on the backdrop, `large/` 384 px on the backdrop,
`cut/` 96 px with clear ground and the soft dark line of today's atlas, `cut-large/` 384 px clear.
The game now draws clear pictures on a plate of its own, so `cut/` drops in as it is; `<Name>.png` fills the whole cell.

`game_atlas.py NEW assets/portraits.png assets/portraits.txt OUT` puts the cut pictures in the order of the game's list (names
with no new picture keep the old one). The game shows OUT's two files from `assets/revamp/portraits/`, if the names are in the
order of `assets/portraits.txt`; without them it shows `assets/portraits.png`.
