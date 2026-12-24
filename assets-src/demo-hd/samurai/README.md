# Katana samurai (demo-hd) - DRAFT 1

Procedural original work (no third-party art). Y-up, metres, +Z forward, character's left = +X, feet on y=0.
Variant 1 only in this draft: `v1/samurai_v1_{stand,guard,marchA,marchB}_lod{0,1,2}.glb`.
Triangles: lod0 ~40k, lod1 ~8.5k, lod2 ~2.4k. Every part is a closed solid with outward faces (checked per part: watertight, positive volume).
Textures (2048x2048, shared by all glbs of a variant, referenced by relative uri): `albedo.png`, `normal.png` (glTF/GL, +Y up), `orm.png` (R=AO, G=roughness, B=metal).
One mesh, one material per glb. Poses: stand (left hand on scabbard, right on grip), guard (chudan, both hands on the grip, blade out, empty scabbard at hip), marchA/marchB (left hand on scabbard, right fist swings).
Rebuild: `src/make_all.py OUT --variants 1 --tex` (needs numpy, scipy, pillow; bpy only for `src/render_views.py`).
