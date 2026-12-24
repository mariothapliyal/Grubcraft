# Village wagon, Grave Hands and graves (graphics revamp)

Models for the graphics revamp, not wired into the game. They use the kit in `../revamp-ember-war-machines`
(parts, atlas, bake) and the Concord materials in `../revamp-concord-siege`. The scripts expect those two folders at
`/tmp/w/src_wm` and `/tmp/w/src_cc`, and this one at `/tmp/w/src_vg`.

Build: `python src_vg/run.py MODULE`, then `FAM=<family> ARGS="..." deliver.sh <folder> x`, which checks and copies.

| Module | Output | Check with |
| --- | --- | --- |
| `village_wagon` | `wild/grubfolk-caravan` | `--like Caravan --triangles 32000,10600,3100,1600` |
| `grave_hands` | `concord/grave-hands` (plain = hidden, `_digging`, `_sprung`) | `--kind prop --triangles 14330,4750,1520,402` |
| `graves` | `common/grave` (plain = medium, `_small`, `_large`) | `--kind prop --triangles 19500,8500,1500,300` |

- `beasts.py` reads the finished revamp horse (`ember/horse`, grey coat) and farmer (`wild/folk-farmer`), bends them on
  to the Caravan's joints and seats the farmer. Their own files are only read.
- `fall.py` changes one clip: in Caravan_Die the old horse rose 0.4 m while rolling over and ended lying in the air. It
  now falls on to its side. The other five clips are the old ones.
- `ground.py` has the earth, the hand bones and the export of several looks from one map set.
- Sizes are in metres (1 tile = 1.65 m); nothing goes below the ground, so no hole in the terrain is needed.

Credit: skulls, long bones and hand bones are from BodyParts3D, (c) The Database Center for Life Science, CC BY 4.0.
