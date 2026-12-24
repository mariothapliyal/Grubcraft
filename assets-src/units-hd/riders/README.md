# Ember horse, riders and bowmen (graphics revamp)

Sources for `revamp/ember/{horse,mounted-samurai,yabusame,yumi-ashigaru,daimyo,onmyoji}` in the project files. Nothing here is wired into the game.

- `src/horse.py`, `horse_low.py`, `horse_out.py`: sculpt, bake (bay, chestnut, grey, white) and export the horse.
- `src/mounted.py mounted|yabusame|daimyo OUT`: builds the soldier standing, bends him into the saddle (`seat.py`), fits the tack (`tack.py`), packs the horse maps beside him. Units: `unit_mounted.py`, `unit_yabusame.py`, `unit_daimyo.py`.
- `src/build_yumi.py OUT`: the foot bowman (`unit_yumi.py`). Bow, arrows, quiver, hat, leg aprons: `archery.py`.
- `src/fixclips.py FILE.glb cheer:CLIP:IDLE|rear:CLIP:IDLE`: corrects faults in the old clips inside a new level 0 file (bow through the hat; a kick where the horse should rear). Names and lengths stay. The builds run it; run it once per file.
- `src/onmyoji.py OUT`: the Onmyoji. First draft by the Ember heroes thread; needs its kit (`units-hd-heroes/src` on `claude/project-thread-jkt69m`, commit d0ff9377) beside it, with the two `62`s in that `body.py` changed to `len(SK.names)` because he has one joint more (`Halo`).
- `src/show.py`: Blender previews of any level and clip.

Needs the shared soldier kit of branch `claude/project-thread-hswuuu` (commit 04ff983) at `/tmp/w/assets-src/units-hd/src`, and the
current models in `/mnt/project-files/assets-src/grubcraft/ember/`, whose joints and clips are kept.

Credits (all CC0): Poly Haven "Horse Head" statue (horse's head and neck), Quaternius horse (joint weights, clips), MakeHuman body, ambientCG scans.
