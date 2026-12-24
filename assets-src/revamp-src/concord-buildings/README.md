# Carrion Concord buildings and walls (graphics revamp)
- `fetch_scans.py` downloads the CC0 scans into `./t` (set `SCAN` to that folder).
- `bones.py` makes `bones.npz` (skull and femur) from the army thread's shared BodyParts3D file.
- `kit.py` charts, meshes, breaking, baking, glb writing. `parts.py` house parts. One script per building.
- `python tenement.py OUT` writes `OUT/tenement/`: every look at four levels sharing one set of maps.
- `render.py` is the Blender preview. Needs: bpy numpy shapely mapbox_earcut embreex trimesh numba opencv-python-headless scikit-image fast-simplification scipy.
