# Yari spearmen for the film piece (demo-film)

Blender-rendered previews only; none of this is in the game. Same scale (metres), axes (Y-up, +Z forward, character's left = +X), bone names and glTF conventions as `assets-src/demo-hd/yari/`, which stays untouched. Original work plus CC0 sources only (MakeHuman base data CC0; ambientCG scans CC0: Fabric045, Fabric062, Leather011, Metal032). Textures sit beside the glbs: `A|B|C/yari_<V>_{albedo,normal,orm}.png`.

## 1. Contact poses (fixed meshes, variants A, B, C, lod0 and lod1)

`A|B|C/yari_<V>_<pose>_lod{0,1}.glb`; poses:

| pose | what |
|---|---|
| `thrust1` | two-handed thrust, deep lunge, spear level at the waist |
| `thrust2` | higher thrust at chest height, shorter step |
| `charge` | running charge, spear low at the hip, tip down |
| `pushed` | braced and shoved back, weight behind the hips, spear angled up |
| `fall` | falling backwards in the air, arms flung, spear tumbling away |
| `body1` | on the ground, on the back, arms out, one knee up, spear beside |
| `body2` | on the ground, face down, one arm overhead |
| `body3` | on the ground, on the left side, curled, spear beside |

Bodies are grounded (lowest body point at y=0; the spear rests at y=0.016). The spear is its own part (`spear*`), the short sword and scabbard stay at the belt. All parts are closed solids (build asserts it).

Rebuild: `cd src; MH_DIR=<makehuman data> python3 make_film.py .. --variants 1,2,3 --lods 0,1 --poses thrust1,...`.

Hands: mesh-measured on all 12 standing film poses, both hands touch the shaft (nearest hand vertex within 0.5-1.6 cm of the axis, 35-55 vertices within 3 cm).

## Known flaws
- Back banners on A and C are rigid sticks on the back: on the supine body they lie under or beside it.
- Dead-body garments use the standing-cloth generator, so no cloth sag or gravity folds yet.

## Update: faces, weight, banners
- Battle faces (baked into each variant's face map): A shouting, B teeth bared and clenched, C grim with the jaw set; brows pulled down, upper lids lower, eyes narrowed. The mouths are painted, the head mesh is unchanged.
- Weight: in `thrust1`, `thrust2`, `charge` the chest leans into the spear, hips and shoulders twist, the head tucks under the hat brim and the front knee bends deeper. `pushed` leans back with the rear leg loaded. Variants differ slightly in lean, twist, head turn and height.
- No back banner on `thrust1`, `thrust2`, `charge`, `pushed` (it stays on stand, fall and the bodies).
- Hands re-measured on the meshes: both hands on the shaft in all 12 poses.

## Update: chipped plates, clips
- Plates: skirt plates, shoulder plates and lame edges are uneven and slightly rounded; chipped lacquer (undercoat, bare iron at the rim, worn lip) runs along every plate edge. Chest, forearm and shin plates share the same chipped-edge map (new atlas rects `lamep`, `lacqp`).
- Neck: a cloth wrap (tenugui) covers the neck seam; sleeve cuffs no longer flare at the wrist.
- Clips for A, B, C: `A|B|C/yari_<V>_film_skinned_lod{0,1}.glb`, same 23 bones, names and order as demo-hd, clips in lod0, 30 fps, no banner. `run` loops, 0.6 s, 2.1 m per cycle (3.5 m/s), spear carried low in both hands. `thrust` (1.6 s: guard, wind-up, two-handed thrust, recover). `stagger` (1.5 s: hit and shoved back, recovers). `fall` (1.5 s: shoved, airborne, lands on his back; the spear leaves the hands and ends on the ground; the final pose equals `body1`). Weights: spear on `weapon.R`, sheathed sword on `hips` (`weapon.L` has no weights).
- Rebuild: `python3 film_skin.py .. --variants 1,2,3 --lods 0,1`.
