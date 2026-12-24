# demo-film samurai (offline film piece)

Demo-only 3D assets. Renders of these are Blender renders, not the game.
Same scale (metres, Y-up, +Z forward), same bone names as demo-hd. Sources: MakeHuman CC0 body, ambientCG CC0 scans, original procedural art.

## hero_red_rough (ROUGH, first pass)
Red-army hero in a two-handed cut/fighting pose, menpo face mask, 4096x5120 maps, ~317k triangles.
Known rough: mask is a blob, neck guard and shoulder plates still flat slabs, no modelled lacing yet, hand fingers clumpy, mud only as texture splashes.
Next: curved layered shikoro/sode with lacing, proper menpo, folds, then the indigo hero.

## Contact poses (v1, v2, v3 x lod0 / lod1)
Files: `v<N>/samurai_v<N>_<pose>_lod<0|1>.glb`, maps (albedo, normal, orm) beside them (same maps as demo-hd, the film pass reuses them).
Poses: cut, parry, charge1, charge2, stagger, fall, kneel, body1 (face down), body2 (on the back), body3 (on his side).
Origin is between the feet on the ground (y=0), +Z is the way he faces. Bodies lie on y=0 with a few cm of slack for mud.
v2 and v3 wear a menpo (v1 stays bare faced), same skeleton-free static meshes, lod0 ~47k and lod1 ~8.6k triangles.
`fall`, `kneel`, `body2` have the sword off the body (lying, planted or flying); `body1`/`body3` keep it in the saya.

### Cut and parry are a matching pair
Place the cut glb at the origin. Place the parry glb rotated 180 degrees about Y and moved to (x 0.10, y 0, z 1.02).
The two blades then cross (closest distance under 2 mm, on the cutter's blade 0.35 of the way from 0.30 m to 0.98 m from the kashira; the parrier's mune meets it).
Any variant can be paired with any other (same poses for all three).

Source scripts for this step: `src/poses_film.py` (pose table), `src/make_film.py` (build), rigpose/samurai2 gained `pitch`/`rroll` root rotation, `'world'` and `'free'` sword frames. Blender render of the pair: /mnt/project-files/demo-film/cut_parry_pair_blender_render_lod1.png (Blender render, not the game).
