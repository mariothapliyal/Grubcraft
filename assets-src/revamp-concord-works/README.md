# Concord field works (graphics revamp)

Bridge set (straight and curved), Ossuary Dam, bone ramp, bone stakes, coffin barricade.

- `works.py OUT [bridge weir earth-ramp stakes barricade]` builds and bakes them, about a minute each. Set `SCAN` to
  the `t` folder that `fetch_scans.py` makes (CC0 scans). Needs shapely, mapbox_earcut, embreex, numba, scipy, opencv.
- `check.sh OUT` checks clear walkways (`check_clear.py`) and runs the shared model check.
- `scenes.py OUT PICTURES` renders the pieces laid as the game lays them (needs bpy).
- `kit.py`, `parts.py`, `bones.*`, `render.py`, `fetch_scans.py`, `CREDITS.md` are copies from the Concord buildings kit
  (`assets-src/revamp-src/concord-buildings` on its own branch). Changes here: a waterline that wets and greens what is
  under it, the ground height for shadows, closed far skulls, and lamps closed underneath.

Piece names and sizes match the Ember set: bridge deck top 0.28, dam walkway 1.00, ramp 0.30 and 5 wide. The dam is
`weir` and the ramp `earth-ramp`, as in the Ember set. A curved bridge uses the same lane pieces, each turned a little.
`earth-ramp` passes the check in its delivery folder; elsewhere the checker takes it for a 1 by 1 model.

Finished files: `/mnt/project-files/assets-src/revamp/concord/<set>/`. Nothing is wired into the game here.
