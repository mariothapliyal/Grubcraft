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
