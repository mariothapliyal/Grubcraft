# Ember heroes, spirits and workers (graphics revamp)

Builds the film-look Oni-Bound, Hands, Ronin, Spectral Samurai and Fire Spirit. Finished files go to
`/mnt/project-files/assets-src/revamp/ember/<model>/`; nothing here is wired into the game.

Run from `src/` with a Python that has bpy 5.3, numpy, scipy, pillow, fast-simplification and rectpack:

- `python hands.py OUT` builds a model (sculpt, unwrap, bake, four detail levels, all old clips). `python hands.py x DRAFT.png` is a quick unbaked look in about two minutes.
- `python show.py DIR NAME OUT.png clip:time:azimuth[:lod[:zoom[:height]]] ...` renders a finished folder. These are Blender renders, not the game.
- `cd kit && python build.py spectral A OUT` builds the Spectral Samurai on the shared soldier kit.

| File | What it holds |
| --- | --- |
| `rv.py` | the pipeline: mesh helpers, scan materials, cloth solver, unwrap, bake, detail levels, export, `draft` |
| `garb.py` | clothes over a body: `Dress.shirt / sleeve / trouser / drape / coat / band / lapel / shin / forearm / sandals / haircap / strands`, `katana`, `strawhat`. Garments that other cloth hangs over go in `Dress.over` |
| `human.py` | MakeHuman body on the game skeleton, shape targets, weights |
| `onmyoji.py` | first draft, never rendered; handed to the archers and cavalry thread |
| `kit/` | copy of the shared soldier kit (branch `claude/project-thread-hswuuu`) plus glow support and `spectral.py` |

Needs: MakeHuman base data in `/tmp/mh`, its skin pack in `/tmp/mhp` (`_shared/mhp` in project files), ambientCG 2K scans in
`/tmp/scan/<ID>/<ID>_2K-JPG_*.jpg`; the kit reads 1K scans from `SCAN_DIR` (`_shared/scan`).
Set `GAME_SKEL` to the model's current glb when its skeleton is not the common 62 joints.

Credits: MakeHuman base mesh, targets and skins (CC0); ambientCG scans (CC0). Everything else is made here.
