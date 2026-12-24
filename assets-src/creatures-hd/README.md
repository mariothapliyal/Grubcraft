# Creatures for the realistic art set

`src/creature_kit.py` is the shared kit: shapes, materials, 2K maps, four detail levels, and weights onto the skeleton
and clips of the creature's current glb. `src/chitin_guard.py` is the Brood Chitin Guard, the pattern for the other
creatures. `src/render_check.py` makes Blender check renders (not the game); red in one means a back face shows.

    pip install numpy scipy pillow trimesh embreex rectpack bpy
    python src/chitin_guard.py OUT --ss 2 --rays 64      # about 45 s; --ss 1 --rays 32 for drafts, about 20 s
    python src/render_check.py OUT chitinguard sheet.png --views front,back,top,head [--clip Walk:6] [--lod 2]
    bash /mnt/project-files/tools/check-model OUT        # the folder must carry the model's name

- A part is one closed surface P(u, v) with four mesh densities, a material and a bone. All levels share one UV layout.
- Stiff plates belong to one bone each. A soft tube runs inside every limb and is all that bends, so shells never stretch.
- Plates are `slab` or `sleeve` (real thickness, rolled lips). Overlaps are steps in the surface, not painted lines.
- `Creature.back_faces(level)` lists parts whose inside shows. It should be empty or a few in 100,000.
- At the lowest two levels legs are plain prisms from joint to joint (`pole`).
- The rig glb is read from the project folder; set `RIG` and `SCAN_DIR` to use other places.

Finished files: `/mnt/project-files/assets-src/revamp/brood/chitinguard/`.
Credits: leather grain from ambientCG Leather030 (CC0 1.0). Everything else is original.

## Siege beasts and clip fixes

- `src/brood_parts.py`: pieces for bigger Brood bodies (whole legs, ringed larval bodies, roof plates, sacs,
  eyes, jaws, feelers). `src/butting_grub.py` uses it; output folder `revamp/brood/butting-grub/`.
- `lie_down()` and `bend_clip()` in `creature_kit.py` change single clips of the old rig. Used for: the Chitin
  Guard's Die (it ended propped on its horn), the Butting Grub's Die (it floated) and its Attack (the horn went
  half a metre into the ground). Every other clip is copied unchanged.
- `render_check.py --scale 2.35` frames the Butting Grub.

## Titan-spawn: camp creatures, the Old Mouth, the Titan's Heart and Titan Scar

Finished files: `/mnt/project-files/assets-src/revamp/wild/<folder>/`. `src/titan_parts.py` holds the shared muscle, bone,
stone, earth and lit pieces.

| Script | Folder | Replaces | Skeleton and clips |
|---|---|---|---|
| `titan_heart.py` | `heart` | Titan Heart | its own (Idle, Cheer) |
| `titan_scar.py` | `scar` | Titan Scar | its own (Idle) |
| `old_mouth.py` | `old-mouth` | Old Mouth (borrowed the Colossus Maw) | Colossus Maw |
| `gutworm.py` | `gutworm` | camp Gutworms (borrowed Burrowers) | Burrowers |
| `bile_toad.py` | `bile-toad` | camp Bile Toads (borrowed Spitters) | Spitters |
| `marrow_golem.py` | `marrow-golem` | camp Marrow Golems and Titan-spawn Tamers (borrowed Shellbacks) | Shellbacks |
| `rib_harpy.py` | `rib-harpy` | camp Rib Harpies (borrowed Drone-Moths) | Drone-Moths |

- Team mask: on the Heart and Scar it is what lights up in the holder's colour; on creatures a worn painted band.
- Die is changed on the Old Mouth, gutworm, bile toad and marrow golem so the body lies on the ground (`loosen`, `lie_down`).

## Props: shots, standards, cocoon, dropped item, Bloodseep

`src/prop_kit.py` builds still objects the same way: `Props(name)`, then `look(name)` for each variant; all looks of a folder
share one set of maps. It holds turned shapes, poles, beams, lashings, cloth and crystals, and wood, metal, cloth, cord,
glass and ember surfaces. `src/prop_check.py DIR OUT.png` renders every look side by side (`--red 2` hides back faces as the game does).

| Script | Folder | Looks | `check-model --kind prop --triangles` |
|---|---|---|---|
| `shots.py` | `common/shots` | arrow (no suffix), fire-arrow, crossbow-bolt, ballista-bolt, fire-pot, rocket, stone, bone-shot, harpoon, acid-glob, glass-shard | `1100,300,98,40`; bone-shot alone `2200,800,236,16` |
| `standards.py` | `common/standard` | Clans (no suffix), concord, choir, brood, fallen (Clans), concord-fallen, choir-fallen, brood-fallen, ancestors | `5500,1900,400,85` |
| `cocoon.py` | `brood/cocoon` | whole (no suffix), hatched | `4300,1300,440,110` |
| `item.py` | `common/item` | one | `2200,850,220,60` |
| `bloodseep.py` | `wild/bloodseep` | sealed (no suffix), open | `8600,3750,1360,255` |

- Shots point along glb +Z with their middle at the origin. Everything else stands on the ground at the origin.
- Standards are full size: 7 high to the flag's top, flag 3.2 by 2 flying to +x. The team mask covers the flag.
- The cocoon is 1 high, to be stretched to the creature inside.
