# Smaller Brood creatures (graphics revamp)

Skitterlings, Spitters, Gnawer, Spawnlings, Burrowers, Reclaimer and Drone-Moths. Each is built from formula surfaces
on the old model's skeleton, with the old clips copied unchanged. Shell and flesh come from the Chitin Guard's kit
(`creature_kit.py`, an unedited copy).

    pip install bpy numpy scipy pillow embreex trimesh rectpack
    python src/NAME.py OUT_DIR                 # four glb files and five 2K maps
    python src/render_check.py OUT_DIR NAME out.png --views q,back,head,top [--lod 2] [--clip all]

Finished files: `/mnt/project-files/assets-src/revamp/brood/NAME/`. The scripts read the old models from
`/mnt/project-files/assets-src/grubcraft/brood/`.

| Model | Triangles at levels 0 / 1 / 2 / 3 |
|---|---|
| skitterlings | 14952 / 4058 / 1212 / 364 |
| spitters | 14464 / 4016 / 1340 / 382 |
| gnawer | 15510 / 4214 / 1266 / 438 |
| spawnlings | 9016 / 2620 / 1058 / 360 |
| burrowers | 16756 / 4826 / 1364 / 498 |
| reclaimer | 19398 / 5728 / 1682 / 486 |
| moths | 22164 / 4918 / 1412 / 508 |

- Spawnlings are the smallest unit and use fewer triangles on purpose. Check them with
  `check-model DIR --triangles 9000,2600,1050,360`.
- Spitters now carry team colour on the chest; the old model had none.
- Red in a check render marks a back face. The small red corners on far-level wings, feelers and spades are a top and
  bottom triangle lying together, not holes.
- Burrower spade claws reach 0.06 tiles below the ground at rest.

After a rebuild, run `../clip-check/fix_clips.py` on the reclaimer and spitters folders: their Die clips sink otherwise.
