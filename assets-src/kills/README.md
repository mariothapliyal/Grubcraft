# Matched kills of riders and heroes

Python that makes both halves of a matched kill together (docs/33, "Riders and
heroes"): the killer on his own rig at the origin, the victim `reach` in front
of him facing back, weapons sent where they are told by IK, so blade and body
meet at the contact frame.

| File | What it holds |
|---|---|
| `kk.py` | glTF rigs: sampling, posing, IK, a small painter for review sheets, and `write` (a file of clips with no mesh) |
| `tips.py` | where a weapon's point and butt are |
| `stage.py` | the actors, a man's library poses, weapon swings, horses' hooves, falls, `Kill` |
| `riders.py` | riders killing men: trample, side cut, point-blank arrow, lance lift |
| `heroes.py` | each hero's own kill of a man |
| `foes.py` | riders killed: cut, speared or knocked down by another rider, one death on each rider's rig, and who deals it |
| `export.py` | writes the clips and each half's line for `models.ron` |
| `lay.py` | the men's halves for what each unit holds, through `lay_weapons.py` (branch `claude/project-thread-hswuuu`, `assets-src/units-hd/tools`; leave the finishers out of its `ember()`) |

It needs numpy, scipy and OpenCV, the models' `<slug>_lod0.glb` and
`_lod2.glb` in `KK_MODELS` (`~/m`), and the fight library in `KK_LIBRARY`
(`~/shared/grubcraft/fight-library`).

    python heroes.py bell                      # a review sheet and measurements
    python foes.py kat:mounted-samurai         # killer:victim
    python export.py OUT mounted-samurai yabusame glass-striders debt-collectors foot \
        usurer undertaker refractor magnate maestro onmyoji bell queen devourer whisperer
    python export.py OUT join
    python lay.py TOOLS OUT ember              # then yumi, pikes, militia, wardens

`OUT/lines/*.json` are the entries of `assets-src/models.ron`. A kill's two
halves must share their length and contact, so change both together. The files
go to the shared folder's `grubcraft/fight-library/`; then bake the unit packs
(`tools/gc_artbake/trial.py`) and `assets/models.pak`.
