# Units HD: realistic men on the game's own skeleton

Scripts that build the Ember men for the graphics revamp. Finished files are in the project folder,
`assets-src/revamp/ember/<model>/`, in the importer's layout (`<model>_lod0..3.glb`, albedo, normal, orm, team).
Nothing here is wired into the game.

## Build

    bash src/fetch.sh                                  # CC0 sources into /tmp
    python src/build.py samurai A OUT [--fast]         # needs bpy 5.3, scipy, pillow, rectpack; about 1 min (fast 40 s)
    python src/build.py yari B OUT
    python src/checkclips.py CLIPS.glb                 # plays every clip in numbers: foot height, stretch

Variants: A is the main look; B and C are saved as `<model>-b` and `<model>-c`.
A build also writes `/tmp/w/<unit>_<variant>_clips.glb`: the same man with the fight-library moves, for viewing only.

## Files

- `body.py`, `mhbody.py`: MakeHuman body refitted into the game's 62-joint T-pose, with weights. `rig.py`: writes the glb with the
  old model's nodes, bind matrices and clips copied unchanged.
- `core.py`: a part is a surface function; every detail level samples the same function with the same UVs.
- `mats.py`: painted materials over scans. `sim.py`: cloth simulation for sleeves, trousers and banners (cached).
- `human.py`: the clothed man, face, banner, swords. `armour.py`: all armour, hats, spear.
- `samurai.py`, `yari.py`: one file per unit. Copy one to start a new unit: `VAR`, `MODEL`, `OLD`, `CLIPS`, `parts(vid)`.

Armour plates are rigid to one bone; skirt plates follow the upper legs. Poles, blades and the spear become thicker prisms
at the two lowest levels. The team mask is on lacing, cords, the banner and the samurai's sash.

## Sources (all CC0)

MakeHuman base mesh, skins and eyes (makehumancommunity.org). ambientCG Fabric045, Fabric062, Leather011, Metal032.
Crest, armour, weapons and all other textures are original.
