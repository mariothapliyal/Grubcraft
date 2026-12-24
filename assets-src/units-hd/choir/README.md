# Choir units, revamp (cut crystal and pewter)

Scripts that build the Shard Choir's units, heroes and siege engines for the graphics revamp. Nothing here is wired into the game.

- `kit.py`: shapes (crystals, plates, tubes, lathes), the four detail levels, the atlas, and the material painter. No outside art: every map is computed.
- `body.py`: the crystal body on the stock men rig. One script per unit builds on it.
- `clipcheck.py old.glb new_lod0.glb`: plays every clip of both and prints how low, high and wide they reach.
- `fix_clips.py`: runs at the end of each soldier and hero build. Tilts the weapon wrist where a clip pushed the weapon underground and lays dead legs flat. Clip lengths and strike timing stay the same.
- `glass_striders.py`, `skyglass.py`, `monolith.py`, `resonance_spike.py`, `shatter_harp.py`, `phase_arch.py`: built on `kit.py` alone. `phase_arch.py` also writes the building stages and wreck pieces (`Model.look`).
- `check-model` options: monolith and shatter-harp `--triangles 30000,10000,3000,800`, resonance-spike `26000,9000,2600,700`, phase-arch `33000,10500,3000,800`.
- `view.py`: preview render (Blender, not the game).
- Build: `pip install bpy scipy pillow` in a venv, then `python prism_lancers.py`. Output goes to `$CHOIR_OUT/<model>/` (default `/tmp/w/out`).
  Skeleton and clips are copied from the current model in `/mnt/project-files/assets-src/grubcraft/choir/`.

## Glass
`paint(chart, u, v, metres per texel)` returns the maps for one flat face or tube. For glass (`frost`, `shadow`, `violet`, `deep`, `clear`) each texel looks
straight into the crystal, finds the back facet it would see and where that facet reflects to, how thick the glass is, and which inner fracture hangs in front.
So albedo already shows depth and still reads as glass on an opaque shader. `pewter`, `iron`, `silver`, `team` (enamel) and `cyan`/`glowviolet` (lights) are the rest.

`glass.png` (linear, same UVs): red = how clear, green = thickness, blue = brightness inside.
Cheap live shader, no scene copy and no sorting:

    let r   = refract(-view, n, 1.0 / 1.5);
    let see = sky_probe(r) * albedo * exp(-absorb * glass.g);      // what shows through, from the sky probe
    colour  = mix(diffuse * albedo, see, glass.r) + sky_probe(reflect(-view, n)) * fresnel(0.04) + emissive;
