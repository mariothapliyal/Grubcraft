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

### Update after coordinator review (lod0 checked)
- Hands: finger packing/adduction search in `rigpose.solve_pose` (ADDUCT), fingers now sit side by side round the hilt instead of fanning out.
- Lower legs: wraps are round, follow the calf, narrow at the ankle and show helical wrapping; shin guards are three curved hanging plates with gaps.
- Mask: full menpo (nose, cheeks, jaw), open snarling mouth with gilt teeth, nostrils, three hanging throat-guard plates (`src/mask.py`); v2 and v3 wear it. v1 is bare with a snarling battle face (expression code taken from the yari thread's `tex.py`, commit 122a365a, same author line of work) and a hair-stroke beard.
- Colour: second map set **indigo** per variant in `v<N>/indigo/{albedo,normal,orm}.png`. Same meshes and UVs: the enemy side just loads these maps (blue hakama, banner and lacing/cord, red removed).
- Armour plates (sode, kusazuri, shin guards, neck guard) are bevelled in `geom.patch_solid`: thinner rounded edge, an extra inset line and slightly uneven edges, for every plate on every variant at lod0/lod1.
- Sleeves: fewer high-frequency folds, no torn-looking ends.
Triangles now ~68k (lod0) and ~11.9k (lod1).

## hero_red (full-quality pass, first version)
`hero_red/hero_red_cut.glb` + 4096x5120 albedo/normal/orm (HERO_TEX=1: mud and wet wear baked in), ~370k triangles, 263 closed parts. Pose `hero_cut`: sword raised over the head and back over the right shoulder, weight on the front foot, hands closed on the hilt.
Added for heroes (lod 3 in `samurai.LOD`): individual lacing cords on the do, kusazuri, sode and neck guard (7 rows with cords), curved layered shoulder plates, bevelled plates, curved blade with an angled kissaki, crest with ridge, snarling menpo with chipped teeth, moustache, cheek wrinkles and rim, throat guard, shoulder/neck fixes.
Camera used for the check render (Blender Cycles, not the game): 3.6 m away, 1.1 m high, 40 degrees to his front left, 62 mm lens, low warm sun from behind his right shoulder, dim orange fill from his left: `src/herorender.py`.
Known weak: cream cloth reads grainy, moustache is a bit blocky, lacquer is still smooth, no mail on the sleeves yet.


### hero_red status (2026-12-24): UNFINISHED, stopped
The separate red hero is paused as he stands (hands closed by per-finger curl + thumb search, smooth one-curve blade, shoulder plates hang, camera 22 deg from front). Detail work moves into the matched v2 cut / v3 parry poses.

### Duel detail (v2 cut red, v3 parry indigo; lod0 only, no back banner on either pose)
Same file names, body poses and crossed blades. Extra detail (src/detail.py + flags in samurai2.py): flat 6 mm braided lacing on chest and shoulder plates, chain-mail forearm sleeve (diamond relief) under seven laced splints, cloth folds on the sleeves, narrowed eyes with lids and a frowning brow, helmet bowl with 20 ribs, rivets and a rolled rim, seven laced neck-guard rows. Maps are unchanged (same atlas rects), so the existing v2 red and v3 indigo maps still fit. lod1 files also have no banner. Pair placement is as above (parry glb rotated 180 deg about Y at x 0.10, z 1.02). Duel camera positions: red from front-left 3 m (2.4,1.45,1.8 looking at 0,1.5,0.35); indigo from behind his right shoulder 2.5 m (0.9,1.75,3.4 looking at 0,1.6,1.0); side 4.7 m (-4.7,1.5,0.55).

Duel round 2: v3 indigo set re-baked (blue-black lacquer, clear indigo lacing, dark indigo cloth), softer kimono weave for all sets, smooth film blade (same crossing, closest ~3 mm) on v2 cut / v3 parry, gilt crest mount on the brim, flatter shoulder cloth, mail and splints tidied, wrist taper. Maps in v1/v2/v3 and indigo/ replaced by the re-bake (same atlas layout).

v1/v2/v3 crowd rebuilt: stand-up cloth collar (eri) closes the neck join (the v1 neck gap), maps re-baked as above.
