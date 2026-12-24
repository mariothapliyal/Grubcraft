# Revamp: wild animals, hamlets, banners, camps and landmarks

Python only (bpy is used just for test renders). Install: `pip install numpy scipy numba xatlas embreex scikit-image fast-simplification pillow trimesh bpy`.

- `src/kit.py` parts, bodies, levels, unwrap, texel baking, glb writer (copies the old rig and clips from today's glb)
- `src/mats.py` materials. Scans: ambientCG 1K sets (CC0) in `/tmp/cg/<Set>/`: ThatchedRoof001A, ThatchedRoof002A, Bricks097, Rock030, Rock035, Rock051, Plaster007, Planks039, Wood060, Fabric030, Leather030, Metal064, Ground054, Moss002, Bark014
  (`https://ambientcg.com/get?file=<Set>_1K-JPG.zip`)
- `src/deer.py [stag]`, `src/birds.py`, `src/quad.py`: animals. `src/hamlet.py [name]`: hamlet; house, hut and barn also get a burnt-out `_damaged` look that shares their maps
- `src/folk.py [farmer porter child]` villagers on `src/mhbody.py` (MakeHuman base body and skins, CC0). `src/oxcart.py`, `src/insects.py`, `src/banners.py`
- `src/marks.py [shrine flag waystation cache barrow hollow]`: Shrine Stone, Rally Pennant and the frontier sites
- `src/hand.sh sub model [like]`: runs the shared model check and copies to the shared folder
- `src/show.py`: test render. `src/uvcheck.py`: faces that got no map area

Output goes to `$REVAMP_OUT/<sub>/<model>/`, each with a `facts.json` (triangles, size).
The birds' Idle/Walk/Run clips are changed: wings are held folded (today's pose splays real feathers). The villagers' arms are re-posed in every clip, because today's elbows bend backwards. Everything else in the clips is as before.
