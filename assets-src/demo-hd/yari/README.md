# Yari ashigaru (demo-hd), variants A, B, C

Blender-built demo models, not the game. Y-up, metres, +Z forward, character's left = +X, feet on y=0.
One static mesh per glb, one material, closed solids with outward faces (checked per part: watertight, positive volume).

Files: `<A|B|C>/yari_<V>_<pose>_lod<N>.glb`, poses `stand`, `brace`, `march1`, `march2`; lod0 about 40.2k, lod1 8.1k, lod2 2.1-2.8k triangles.
Textures (2048x2560, shared by all glbs of a variant, **external relative uris**, keep them next to the glbs):
`yari_<V>_albedo.png`, `yari_<V>_normal.png` (glTF/GL +Y), `yari_<V>_orm.png` (R=AO, G=roughness, B=metal).
Variants: A older rectangular face, back banner; B young oval face, pale skin, lean, wide flat hat, no banner, no shoulder plates, lighter faded jacket; C heavy square face with beard, wide banner, forearm guards, dark jacket and lighter trousers.
Colour: one set. Saturated indigo jacket, trousers and back banner (the demo recolours blue to red); skin, wood, iron, lacquer, rope stay unsaturated; no red anywhere.

Kit: MakeHuman body posed with its skeleton (hands closed on the shaft), indigo jacket and wide trousers fitted to the posed body, dark lacquer chest plate and short plate skirt, small shoulder plates, shin guards, straw sandals, conical jingasa with chin cord, hair tied at the back, short sword at the belt, 2.34 m spear (upright in stand/march in the right hand, level in both hands in brace), back banner (sashimono) with a white mon.

## Rebuild
```
pip install numpy scipy pillow fast-simplification   # bpy only for the preview renders
python src/fetch_makehuman.py /tmp/mhd && export MH_DIR=/tmp/mhd
python src/fetch_scans.py                              # ambientCG CC0 photoscans (SCAN_DIR, default /tmp/scan)
python src/make_yari.py OUT --variants 1,2,3 --tex   # 1=A 2=B 3=C
python src/prev_port.py 1 stand 0 out.png front,side,back,top   # flat-colour Blender preview, backfaces magenta
python src/render_tex.py out.png 460 front,back,top A/yari_A_stand_lod0.glb   # textured Cycles render
```
Scripts: `mhbody.py` body + skinning, `rigpose.py` poses and closed-hand grip, `bodyparts.py` head/hands/feet solids, `samurai2.py` garments, armour, banner and the builder (`build2`), `samurai.py` poses, variants, spear, hat, hair, `geom.py` closed-solid primitives, `tex.py` + `atlas.py` procedural PBR atlas, `export_glb.py`.
The builder started from the samurai thread's scripts (same MakeHuman body), changed to a spearman.

## Sources and credits
- Body mesh, skeleton, weights, shape targets: MakeHuman 1.x system assets, CC0 1.0 (https://github.com/makehumancommunity/makehuman). Downloaded at build time, not vendored.
- Photoscanned CC0 materials from ambientCG (https://ambientcg.com, CC0 1.0): Fabric045 (linen, jacket), Fabric062 (cotton weave, trousers, banner), Leather011 (leather), Metal032 (iron); fetched by `src/fetch_scans.py`, used for surface detail and roughness, tinted by our palette (code shared with the samurai thread's build).
- Everything else (garments, armour, hat, spear, banner, face paint, faded indigo dye) is original procedural work. Nothing NC/ND, nothing from commercial games.

## Known flaws
- Sleeve cuffs end in a slightly flared disc at the wrist; faint seam at the neck; lod2 hands are plain fists.
- Face paint is procedural (lids half closed, brow shadow) and still plain.
- Brace: right hand at the hip, left hand forward, spear straight ahead; arms are natural but the stance is stiff.
- Static meshes only; the shared skeleton is the samurai thread's job.
- No reenactor reference photo was available; built from written descriptions of ashigaru kit.

## Skinned / animated (shared 23-bone skeleton)

`yari_<V>_skinned_lod{0,1,2}.glb` per variant: the samurai thread's skeleton (23 bones, same names and order, no scales), max 4 weights/vertex. Clips are in lod0 (30 fps, loops, last key = first, in place): `idle` 3 s, `march` 1.1 s / 1.28 m per cycle (spear upright in right hand, left arm swings), `brace` 3 s (spear level, both hands on it, small breathing/sway). Spear is weighted to `weapon.R`, banner parts to `banner`, hat/hair/chin cord to `helmet`, short sword + scabbard to `hips` (`weapon.L` has no weights). Armour plates are rigid on one bone. Build: `python3 skinexport.py OUT --variants 1,2,3 --lods 0,1,2` (needs MH_DIR). Preview: `render_clip.py` (Blender render, not the game). In brace both grips are solved against the moving spear each frame, so both hands stay on the shaft. Lowest levels are about 1.8-2.1k tris.

Round 3: darker leg wraps and thicker straw sandals, lighter banner blue, lower upper lids; march has a bent elbow, shoulder roll and head bob (body motion from the samurai thread's march, commit 254286df); new clip `march2` (same 1.1 s / 1.28 m, bigger lagging arm swing); brace grips moved so both hands actually reach and close on the shaft (the left hand used to float above it).
