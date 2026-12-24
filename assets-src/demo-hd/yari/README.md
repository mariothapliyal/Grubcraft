# Yari ashigaru (demo-only models, not for the game)

Built from scratch with `src/` (numpy + Blender only for render checks). 1.62 m adult proportions (~7.5 heads), Y-up metres, facing +Z.

- `A/` `B/` `C/`: one folder per variant. Files `yari_<V>_<pose>_lod<N>.glb`.
- Poses: `stand`, `brace` (spear levelled, both hands closed on the shaft), `march1`, `march2`.
- LODs: 0 ≈ 40k, 1 ≈ 8k, 2 ≈ 2k triangles (see the `tris` printed by `src/export.py`).
- One mesh, one material per file. Textures sit next to the glb and are referenced by relative uri
  (`yari_<V>_albedo.jpg`, `_normal.png` (OpenGL, +Y up), `_orm.png` (R=AO, G=roughness, B=metal)), 2048x2048,
  shared by every pose and LOD of that variant (UVs are parametric, so all LODs and poses use the same atlas).
- Every part is a closed solid with outward faces (checked with trimesh per part for every file). Tangents are included.
- Textures are procedural original work; no scanned or downloaded sources.

Rebuild: `python3 src/export.py A A` (needs numpy, scipy, trimesh, pillow; bpy only for `src/render_tex.py`).
