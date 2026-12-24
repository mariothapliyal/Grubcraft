# Demo film props

Models for the offline film piece. Everything here is original work or CC0 (ambientCG 2K sets regraded, see below). All
pictures in `previews/` are Blender renders, not the game. Y-up, metres, glTF 2.0 `.glb` with the maps beside it in
`textures/` (external URIs, `textures/<name>_albedo|normal|orm.jpg`; albedo is sRGB, normal is OpenGL +Y, ORM is R=AO G=roughness B=metal).
Every part is a closed solid with faces outward (single sided). Ground is y = 0.

| File | Size (m, x y z) | Triangles | Notes |
|---|---|---|---|
| back_banner_cloth_red.glb / _indigo.glb | 0.41 x 1.10 x 0.13 | 160,200 each | Same mesh, two albedos (own colour only, off-white crest and trim). Origin at the middle of the pinned top edge, hangs down -Y, back faces +Z. The indigo glb shares the red one's normal and ORM maps. 2048 x 5632 maps. |
| broken_spears.glb | 2.41 x 1.26 x 1.94 | 1,044 | Yari with head, snapped shaft, shaft piece, spear stuck leaning, butt with ferrule. |
| arrows_in_ground.glb | 1.47 x 0.74 x 0.81 | 19,360 | Ten arrows leaning, heads buried, three feather vanes each, one lying. |
| helmets_hats.glb | 1.54 x 0.39 x 1.53 | 8,820 | Kabuto on its side, two jingasa, one sugegasa. |
| torn_banner_pole.glb | 0.98 x 3.05 x 0.15 | 66,792 | Nobori cut in ragged strips on a leaning bamboo pole with crossbar. |
| fallen_banner.glb | 1.14 x 0.09 x 2.15 | 62,968 | Crumpled nobori in mud (nobori_mud maps) beside a snapped pole. |
| burnt_farmhouse.glb | 14.1 x 6.9 x 11.7 | 116,892 | Same 12 x 8 m footprint as the demo-hd farmhouse, veranda faces +Z. Embers are a separate emissive map (see below). |
| castle_keep.glb | 30.0 x 29.9 x 24.0 | 4,816 | Three-tier keep on a curved stone base with a corner turret, for the middle and far distance. Low-detail maps on purpose. |

## Crest
The five-leaf crest (five broad rounded leaves with veins in a thin ring) is drawn in `source/film_textures.py` (`crest5`) and is the same
on the banner cloth and the nobori maps, matching the soldiers' crest.

## Embers (burnt farmhouse)
Materials `char_ember` and `ash_ember` have an emissive map (`textures/char_ember_emissive.jpg`, `ash_ember_emissive.jpg`) with thin orange
cracks, used on some beam ends, deck boards and four ash heaps. The glb sets `emissiveFactor` to 1; set it to 0 or ignore the emissive
input to switch the embers off. No other material is emissive.

## Licences
All geometry is original (built by script). Textures: own procedural maps (cloth weave, crest, feather, hat, char, ash, soot, burnt thatch,
gilt) plus regraded CC0 sets from ambientCG (Metal064, Wood060, Planks039, Rock030, Plaster007, RoofingTiles012A and others, also used
by `demo-hd`, whose texture files were copied, not changed). No attribution is required for CC0.

## Known flaws
- Spears, arrows, hats and the kabuto are first versions; arrow vanes and the kabuto are the roughest parts.
- Burnt farmhouse has one detail level only; the thatch clumps are small.
- Castle keep has no interior and simple window boxes.

## Rebuild
```
python source/build_spears_arrows.py .     python source/build_helmets_hats.py .
python source/build_banners.py .           python source/build_banner_cloth.py .
python source/build_burnt_farmhouse.py .   python source/build_castle_keep.py .
python source/film_textures.py AMBIENTCG_DIR textures <names>   # maps
```
Needs `bpy` only for previews (`source/preview.py model.glb out.png view`); the glb writer is plain numpy (`source/film_lib.py`).


## Final polish notes (Dec 24)
Triangle counts now: spears 3.6k, arrows 45.8k, helmets 18.3k, keep 22.3k, burnt farmhouse 126.7k. Preview renders (Blender, not the game) use a ground plane at y=0; an earlier preview had it 2 cm low, which made lying pieces look like they floated. Materials added since the first draft: ishigaki, wood_fresh, mud, lacquer, gilt, rust, hat, feather, char, ash, ember maps.
