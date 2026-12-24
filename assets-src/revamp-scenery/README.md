# Scenery for the graphics revamp

Trees, plants, rocks and the bone waste set, built by script. The finished models are in
`/mnt/project-files/assets-src/revamp/scenery/<model>/`; nothing here is wired into the game yet.

| Script | Makes |
|---|---|
| `fetch.py` | downloads the CC0 scans (leaves, bark, rocks) into `$SCN_WORK` |
| `tree_atlas.py`, `trees.py`, `impostors.py` | the shared 4K tree sheet, ten trees with felled versions, sawn stumps, logs, far-distance pictures |
| `undergrowth.py` | the shared 2K sheet and eleven plants |
| `rocks.py` | boulders, crag, slab, pebbles, scree, old stump |
| `bones.py` | the shared 2K bone sheet, ribs, spire, marrow vein, grub seep |
| `look.py` | check pictures |

Run each with the output folder: `SCN_WORK=<work folder> python trees.py OUT`. Python needs `bpy`, `cv2`, `numpy`, `scipy`.
Trees: `tree_atlas.py OUT/_trees`, `trees.py OUT`, `impostors.py bake OUT TMP <names>`, `impostors.py pack OUT TMP`.

## What the renderer needs to know

- Seasons and fire swap one texture: `albedo_{spring,summer,autumn,winter,snow,charred}.png`. `albedo.png` is summer.
  Rocks and bones have only `albedo_snow.png`.
- Leaves and grass: alpha cut-out at 0.4, two-sided, normals already point out of the crown (do not flip them on back faces).
- `COLOR_0`: rgb is occlusion, alpha is wind sway, not opacity.
- Level 3 of a tree is a picture of it on a few cards, with one lying flat for the view from above.
- `marrow-vein` and `grub-seep` have a faint `emissive.png`.
- Triangle counts are in each model's `facts.json`; pass them to `check-model --triangles`.

## Sources, all CC0

- ambientCG: Bark001/006/007/010/012-015, LeafSet002/007/012-016/019/024/030, Foliage001-006, FlowerSet001, Moss002, Rock035, Snow010A.
- Poly Haven: namaqualand boulders and rocks, rock_moss_set_01 and _02, tree_stump_01.
