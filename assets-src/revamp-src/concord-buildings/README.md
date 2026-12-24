# Carrion Concord buildings, towers, walls and gates (graphics revamp)

Pure Python (numpy, shapely, embree, OpenCV); Blender only draws the previews. One script per building, plus
`walls.py <bone-fence|ossuary-wall|mausoleum-wall>`.

    python tenement.py [OUTDIR]         # writes OUTDIR/tenement/*.glb and its maps
    python prof.py tenement [look]      # triangles by part, before baking
    python render.py OUT.png W H SPP 'a.glb@x,y,turn;...' 'cam>target@lens'
    tools/check-model OUTDIR/tenement   # in the project files; must pass

- `kit.py` atlas, materials, baking, glb export, breaking walls along their joints. `bones.py` makes `bones.npz` (real
  skull and femur, BodyParts3D, CC BY 4.0). `parts.py`, `parts2.py` house parts, towers, yard goods.
- Working axes: Z up, front is -Y. A building's `draw(L)` reads `L.look` (final, s1, s2, s3, damaged, pieces) and `L.lod`.
- Walls: one tile = 1 unit, a run is one tile along the model's z, outside faces +x, posts stand on the joints.
- Gates: doorway clear for |y| < 1.42 (1.84 high for the Iron Gate, 1.80 to 1.89 for the Gate of Debts, walk at 2.0).
  `_leaf` and `_leaf_broken` hang at x = -0.27 and x = -0.49.
- Triangle targets that differ from the brief are in `targets.txt`.

## Which wall file is which wear look

| Game's `StructureView.wear` | File |
|---|---|
| Sound | `<wall>_lodN`, `<wall>_run_b` (and `_run_c` for the bone fence), `_half_run` |
| Cracked (under 75%) | `<wall>_cracked` |
| Bare (under 50%, battlements gone) | `<wall>_battlements_lost` |
| Gap (under 25%, rubble opening foot can squeeze through) | `<wall>_breach`: open almost to the ground, stubs at both ends |

`<wall>_partial_gap` still stands a third of the wall's height in the middle, so men could not walk through it: use it
only as a step between Bare and Gap. Posts have one look for every state.

## Grave Bank and Burial Ditch
`python earthworks.py grave-bank` and `python earthworks.py burial-ditch` build every tile piece to
`/mnt/project-files/plans/bank-and-channel-layout.md`. The straight, `end`, `side` and `middle` do nearly all the work; corner,
tee and cross are only for square meetings. Sections are exact and free of bumps at open sides, so tiles butt.
`python tiles.py OUT.png bank|ditch|moat` renders them joined up (the ditch views cut the ground away).
Own triangle targets are in targets.txt.

## Chips and torches (shared by every faction)
`python debris.py chips` and `python debris.py torch`; they go to `revamp/common/`. Chips: `timber1..3`, `stone1..3`, `bone1..3`,
`crystal1..3`, `shell1..3`, longest side 0.25 m, pivot at the middle so they can tumble; the look with no suffix is timber1.
Torches: `hand` (0.58 m, grip at 0.10 to 0.20) and `standing` (1.7 m, also the look with no suffix), foot at y=0. The heads
glow like embers; the flame itself is left to the game's effects.
