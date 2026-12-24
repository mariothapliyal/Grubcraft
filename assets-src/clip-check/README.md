# Clip check

`check_clips.py FOLDER...` measures, over every key of every clip the game plays, feet, weapons and bodies in the ground,
creatures that float, weapons that leave the hand, and bodies that end up in the air or propped after death. It reads
`<model>_lod0.glb`. Look at a render before calling a listed line a fault: lying men press 0.15 to 0.3 m into the soil
unnoticed, and the Choir's engines hover by design.

`fix_clips.py FOLDER... [--down] [--dry]` lifts a body out of the ground (or sets it back down) by moving only the root's
height along a smooth curve. Clip length, strike timing and poses stay the same. It edits the finished files, so run it
again after rebuilding a model.

Used on 25 December 2026 (NZ) on the finished Brood files: Shellbacks, Reclaimer, Spitters (Die), and the Colossus Maw
with `--down` (Attack, Attack2, Die, Hit, Run, Walk).

A copy is in `/mnt/project-files/tools/clip-check/`. Set `GRUBCRAFT_ASSETS` to a checkout's `assets-src` folder there; without it
every clip is checked, including ones the game never plays.
