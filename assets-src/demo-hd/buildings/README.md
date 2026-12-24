# Demo-HD buildings: farmhouse and props (work in progress)

First draft: weathered Japanese farmhouse (12 x 8 m walls), `models/farmhouse_lod0.glb` and `models/farmhouse_lod2.glb`.
Previews in `previews/` are **Blender (Cycles) renders, not the game**, with backface culling emulated.
Y-up, metres, origin at the ground centre of the plan, veranda faces +Z. Every part is a closed solid with faces
pointing outward (checked in `source/glb_lib.py` when each glb is written). Textures are embedded 2K JPEGs.
Full README (triangle counts, licences, known flaws) comes with the finished set.
