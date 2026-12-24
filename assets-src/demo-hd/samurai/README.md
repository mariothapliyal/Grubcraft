# Katana samurai (demo-hd) - DRAFT 1

Procedural original work (no third-party art). Y-up, metres, +Z forward, character's left = +X, feet on y=0.
Variant 1 only in this draft: `v1/samurai_v1_{stand,guard,marchA,marchB}_lod{0,1,2}.glb`.
Triangles: lod0 ~40k, lod1 ~8.5k, lod2 ~2.4k. Every part is a closed solid with outward faces (checked per part: watertight, positive volume).
Textures (2048x2048, shared by all glbs of a variant, referenced by relative uri): `albedo.png`, `normal.png` (glTF/GL, +Y up), `orm.png` (R=AO, G=roughness, B=metal).
One mesh, one material per glb. Poses: stand (left hand on scabbard, right on grip), guard (chudan, both hands on the grip, blade out, empty scabbard at hip), marchA/marchB (left hand on scabbard, right fist swings).
Rebuild: `src/make_all.py OUT --variants 1 --tex` (needs numpy, scipy, pillow; bpy only for `src/render_views.py`).

## Rebuild on a real body (second version)

The first draft (capsule limbs) was replaced. Variant 1 is now built from a MakeHuman
base body (see credits) posed with its skeleton; clothes are continuous garments fitted
to the posed body, armour is fitted over them, hands are closed on the grip.
Build: `src/fetch_makehuman.py`, then `src/make_all.py OUT --variants 1 --tex`.
Files: `v1/samurai_v1_{stand,guard,marchA,marchB}_lod{0,1,2}.glb` (about 48k / 8.5k / 2.7-4.3k
triangles), one shared `albedo.png`, `normal.png`, `orm.png`. Single colour set: saturated red
cloth and lacing, everything else desaturated (so a renderer can recolour red to indigo).

### Sources and credits
- Body mesh, skeleton, skinning weights and shape targets: MakeHuman 1.x system assets,
  CC0 1.0 (https://github.com/makehumancommunity/makehuman). Downloaded at build time, not vendored.
- Everything else (garments, armour, helmet, sword, textures) is original procedural work.
- Photoscanned CC0 materials from ambientCG (https://ambientcg.com, CC0 1.0): Fabric045 (linen, kimono and
  tabi), Fabric062 (cotton weave, hakama, lacing, banners), Leather011 (leather), Metal032 (iron).
  Fetched by `src/fetch_scans.py`; used for surface detail and roughness, tinted by our palette.
- No NC/ND material; nothing from commercial games.

### Variants
1 kuwagata horns, bearded, sashimono back banner; 2 crescent crest, younger, pale kimono, no banner;
3 blade crest with face mask, rust-red kit, taller nobori-style officer banner. All three share the
red colour set so a renderer can recolour red to indigo.

### Known flaws
Shoulder plates are slightly stiff; sleeves a little baggy; toes of the bare feet are still the body
mesh under off-white tabi colour; lacquer, lacing and face are still procedural; variant 3 LOD2 is 3.7-6.2k
triangles (target 2k); no reference-photo comparison yet; face texture is plain painted.

### Which script does what (src/)
- `fetch_makehuman.py`: downloads the CC0 MakeHuman data to /tmp/mh (MH_DIR overrides).
- `mhbody.py`: loads the base mesh, applies shape targets, rig, weights; FK, skinning, bone aims.
- `rigpose.py`: poses the body (spine, legs and arms IK, closed hand on a grip with finger curl).
- `bodyparts.py`: cuts head, hands, feet out of the body as closed solids; ray caster.
- `samurai2.py`: the builder (`build2`): fitted kimono/hakama/sleeves, armour, helmet, sword.
- `samurai.py`: POSES, VARIANTS, LOD settings, sword and helmet parts. `geom.py`: closed-solid primitives.
- `atlas.py`, `tex.py`: texture atlas layout and procedural PBR painting. `export_glb.py`: glb writer.
- `make_all.py`, `render_views.py`, `sheet.sh`: batch build and Blender preview renders.

## Skinned version (v1 first)
`vN/samurai_vN_skinned_lod{0,1,2}.glb`: same mesh as `stand` (bind pose = stand), skinned on one shared skeleton.
lod0 carries the clips `idle` (3 s, 90 frames), `march` and `march2` (1.1 s, 33 frames each, same 1.28 m stride; march2 has a bigger, lagging right-arm swing and slightly different sway), 30 fps, looped (last key = first). The march clips tilt the shoulders and nod the head;
lod1/lod2 have the same skeleton and bind pose, no clips. Built by `src/skinexport.py` (needs the MakeHuman data
and the ambientCG scans like the static build).
- Skeleton, 23 bones, no scale, no finger bones, generic names, order fixed:
  hips, spine, chest, neck, head, helmet, banner, then for L and R: clavicle, upperarm, forearm, hand, thigh, shin, foot
  (names `clavicle.L` ...), then `weapon.L` (child of `hand.L`; it follows the hips so the sheathed sword stays at the belt) and `weapon.R` (child of `hand.R`, no weights on the samurai; for a spear carried in the right hand). 23 bones.
  Bones are rotations plus translations only. Y-up, metres, feet at y=0, facing +Z.
- At most 4 weights per vertex, normalised. Armour plates are rigid, each fully on one bone: do, munaita, shoulder
  straps on chest; sode on upperarm; kote and cuffs on forearm; shin guards and ties on shin; waraji on foot;
  skirt plates on the thigh of their side; helmet parts on helmet; sword and scabbard on weapon; banner, pole and
  crossbar on banner. Body, kimono, sleeves, trousers, leg wraps and obi are blended from the MakeHuman weights.
- The march is in place (no root travel). One full cycle (two steps) covers **1.28 m** of ground in 1.1 s
  (about 1.16 m/s); move the character that far per cycle so the feet do not slide.
- The hands stay closed on the grip, so there are no finger bones; for a spear, bind it to `weapon.R` and change `left`/`right`
  modes in `src/skinexport.py` (`idle_params`, `march_params`).

### Guard loop (drawn katana, two hands)
`vN/samurai_vN_skinned_guard_lod{0,1,2}.glb`: same skeleton (bone names and order unchanged), bind pose = the `guard`
pose, clip `guard` (3 s, 90 frames, 30 fps, seamless loop, in place) in lod0. The drawn sword (hilt, blade) is weighted to
`weapon.R` and moves as one rigid piece; the empty scabbard stays at the belt on `weapon.L`. Both hands stay closed on the
grip. Use these files for front ranks; use the `skinned` files for idle and march. Build: `src/skinexport.py OUT --kind guard`.
Triangle counts: lod0 45-48k, lod1 about 8.5k, lod2 about 2.8-3.1k for all three variants.
