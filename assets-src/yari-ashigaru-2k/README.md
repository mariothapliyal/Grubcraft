# Yari Ashigaru 2K (test soldier)

A commercial-grade test of one soldier, made to swap for today's Yari Ashigaru (`shared:grubcraft/yari-ashigaru/`). Not merged into the game pack.

**Contract with the old model (checked by `source/verify_glb.py`):** same armature `Ashigaru_Rig` (62 bones, same names, order, hierarchy, rest pose and inverse bind), all 24 actions, one skinned mesh `YariAshigaru` with one material `YariAshigaru`, one UV set, tangents, at most 4 weights per vertex (normalised), feet on z = 0, spear 100% on `Wrist.R`. 36,793 triangles, 17,111 vertices.

**Maps (2048 px):** `albedo.png` (sRGB), `normal.png` (tangent space, OpenGL +Y), `orm.png` (R = AO, G = roughness, B = metal), `team.png` (white where the team colour replaces albedo), `emissive.png`.

**How it differs from the old one:**
- A real human head and neck (MakeHuman base mesh, CC0) with eyes, brows, lips, stubble, hair and topknot, instead of the farmer's block head.
- Surfaces baked from Poly Haven CC0 photoscans (denim, linen, hessian, brown leather, lacquered cherry wood, rusty metal, thatch), box-projected on a high-poly source, with cloth folds, lacquer over a wood grain, edge wear down to iron, and kozane (small plate) grooves on the armour.
- New kit: leather belt, pouch, bamboo water tube, hand guards, under-collar.

**Rebuild:** `python3 source/fetch_textures.py DIR`, then with Blender's `bpy` (PyPI, 5.3): `GC_TEXDIR=DIR python source/build_ashigaru.py -- OUT` and `python source/export_lowpoly.py -- --src OUT/ashigaru.blend --work WORK --out OUT` (about 25 minutes on 4 cores). The rig comes from Quaternius Ultimate Modular Men (Farmer.gltf, in the project's shared folder, not in the repo). `source/showcase.py` renders the Blender pictures from the exported glb and maps.

## v3 (denser sculpted model)
36,793 tris, 30,285 verts. Real geometry: stepped chest lames, flared two-tier skirt with gaps, three stacked shoulder plates standing off the arm, team-colour sash with knot and tails, katana and wakizashi, thick hat with lip, round chin cord, larger cloth folds. Materials retinted to linear albedo targets (lacquer ~0.06-0.12, cloth lighter and bluer, bright lacing, team sash), blade no longer rusty, AO only in crevices. Same rig, bind, 24 actions, one mesh and material (verify_glb.py).
