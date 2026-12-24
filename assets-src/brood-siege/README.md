# Brood siege beasts: Climbing Hulk and Spitting Gorge

Script-built models for the graphics revamp. Not wired into the game.

    cd src
    python gorge.py OUT/spitting-gorge
    python hulk_looks.py OUT/climbing-hulk      # the walking model and all its looks (hulk.py alone builds only the walker)
    python look.py OUT/climbing-hulk climbing-hulk check.png --views q,rear --clip Attack:36

Needs numpy, scipy, pillow, trimesh with embree, rectpack, shapely, and bpy for `look.py`. The old models under
`/mnt/project-files/assets-src/grubcraft/siege/brood/` give the skeletons and clips.

| Model | Triangles, near to far |
|---|---|
| spitting-gorge | 29226 / 11344 / 3552 / 712 |
| climbing-hulk | 41192 / 14578 / 3858 / 880 |
| climbing-hulk_stage1 | 8064 / 2940 / 1042 / 400 |
| climbing-hulk_stage2 | 9244 / 3638 / 1444 / 528 |
| climbing-hulk_stage3 | 27678 / 9954 / 2914 / 690 |
| climbing-hulk_whole | 41192 / 14578 / 3858 / 880 |
| climbing-hulk_piece1 to 4 together | 47602 / 18029 / 4884 / 1500 |

- Sizes are the old ones: the Hulk's deck, hinge and ramp sit exactly where they did, so the ramp meets the same wall height.
- The looks and pieces are still models in metres and share the walking model's one texture set. `facts.json` holds the
  pieces' centres; each piece has its origin at its centre and its node puts it back in place.
- `_whole` is the standing tower in the first frame of Idle (ramp tip folded).
- The Hulk's ramp used to slope down through a wall's parapet. It now rises to clear a 4.37 m one and its tip lies level (`dock`).
- `fit_gate.py` draws in the tips of the walking Hulk's shin thorns so it is 2.61 tiles wide in the game and fits a gate (2.64). `hulk_looks.py` runs it.
- Clip changes: the Gorge's acid now stays in its throat in every clip but Attack, and the Hulk's death ends on the
  ground (it hung 0.2 m above it). Everything else in the clips is the old data.
- `look.py` paints back faces red. On far cloth and plates the two sides coincide, so red patches there are not holes.

`creature_kit.py` and `giants.py` are copies of the Chitin Guard and giants threads' files with small additions
(`kneeball`, `follow`, `settle`, the far leg tube).
