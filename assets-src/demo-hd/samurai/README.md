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
- No photoscanned textures yet; no NC/ND material; nothing from commercial games.

### Known flaws
Shoulder plates (sode) are still too stiff and boxy; sleeves are baggy; hakama texture is
noisy; no sashimono/nobori banners yet; face texture is painted and plain; variants 2 and 3
are still the old capsule build until rebuilt.

### Which script does what (src/)
- `fetch_makehuman.py`: downloads the CC0 MakeHuman data to /tmp/mh (MH_DIR overrides).
- `mhbody.py`: loads the base mesh, applies shape targets, rig, weights; FK, skinning, bone aims.
- `rigpose.py`: poses the body (spine, legs and arms IK, closed hand on a grip with finger curl).
- `bodyparts.py`: cuts head, hands, feet out of the body as closed solids; ray caster.
- `samurai2.py`: the builder (`build2`): fitted kimono/hakama/sleeves, armour, helmet, sword.
- `samurai.py`: POSES, VARIANTS, LOD settings, sword and helmet parts. `geom.py`: closed-solid primitives.
- `atlas.py`, `tex.py`: texture atlas layout and procedural PBR painting. `export_glb.py`: glb writer.
- `make_all.py`, `render_views.py`, `sheet.sh`: batch build and Blender preview renders.
