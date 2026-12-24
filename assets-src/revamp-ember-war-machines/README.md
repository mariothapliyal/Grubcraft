# Ember war machines (graphics revamp)

Scripts that build the Ember Rocket Cart, Battering Ram, Ishibiya, Seiro (siege tower) and War Kite: four detail
levels, one shared 2K texture set per model, and the current game model's own bones and clips. The finished files are in the
project folder, `assets-src/revamp/ember/<model>/`. Nothing here is wired into the game.

- `wm.py` builds parts and packs the texture sheet; `parts.py` has wheels, lanterns, banners and cloth; `crew.py` puts the
  revamp soldier on a machine's bones; `bake.py` paints the maps; `export.py` writes the files.
- One script per model: `rocket_cart.py`, `battering_ram.py`, `ishibiya.py`, `seiro.py`, `war_kite.py`.
- `looks.py` writes the Seiro's three assembly stages, damaged look and four collapse pieces. `dock.py` changes its Attack
  clip so that the gangway lands about 3 degrees above level (it was 19.5 degrees down) and clears a 4.37 m parapet.
- Build with `python run.py seiro`, then `deliver.sh seiro 36000,11000,3000,1100`, which runs the project's `check-model`.
  Paths point at a scratch folder, `/tmp/w`; the Python environment needs bpy, numpy, scipy, trimesh, embreex and Pillow.

Credits: surface scans from ambientCG (CC0); the crew is the revamp yari soldier, whose body is from MakeHuman (CC0).
Everything else is original.
