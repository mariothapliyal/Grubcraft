# Carrion Concord units, heroes and siege: revamp models

Scripts that build the Concord models at `/mnt/project-files/assets-src/revamp/concord/<model>/`.

- `src/mats.py`: the shared Concord materials (old bone, brass, green bronze, iron, cloth, leather, wood, paper, stone). `make(name)` gives a Blender material; look values are in `SPEC`.
- `src/fetch_scans.py`, `src/fetch_bones.py`: download the CC0 scans and the skeleton.
- `src/skeleton.py`: the anatomical skeleton laid on the game's human rig, with hands closed round a weapon.
- `src/cloth.py`, `props.py`, `geo.py`: draped and torn cloth, small props, mesh pieces.
- `src/build.py`: bakes one 2K map set and writes four detail levels on the current model's rig. `src/units/*.py`: one script per model.
- `src/run.sh UNIT` builds one; `src/shots.sh` and `src/preview.py` render it; `src/seethru.py` finds see-through spots.

Credits: BodyParts3D, (c) The Database Center for Life Science, licensed under CC Attribution 4.0 International (skeleton).
ambientCG (CC0) material scans. MakeHuman (CC0) human bodies.
