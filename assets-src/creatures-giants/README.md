# Giant Brood creatures and heroes, high-detail rebuild

Scripts for the Mantid Reapers, Shellbacks, Broodmother Bulk, Colossus Maw, The Queen-in-Waiting, The Devourer and
The Whisperer. Each is drawn from formulas, at four levels of detail, onto the skeleton and clips of the current model.

- `src/creature_kit.py`: copy of the Chitin Guard thread's kit (surfaces, sweeps, painting, glb writer). Its home is
  `assets-src/creatures-hd/`; take newer versions from there.
- `src/giants.py`: shared parts on top of it: back plates, ringed bodies, whole legs, arms, larval skin, acid sacs, wings.
- `src/units/<name>.py OUT_DIR`: builds one creature: `<name>_lod0..3.glb` (clips in lod0 only) and the five maps.
- `src/look.py`: Blender renders and clip sheets. `src/b.sh NAME VIEWS`: build and render. `src/export.sh NAME...`: copy
  to the shared `assets-src/revamp/brood/` folder and check.

Needs Python with bpy, numpy, scipy, pillow, trimesh, embreex and rectpack. The Bulk keeps the exact size of the first
model, because it is the test for every gate and passage.
