# Brood bridges, dam, ramp and field works (revamp)

Six models from Python scripts: closed formula surfaces, four detail levels, one set of maps each.
`src/export_all.sh OUT [DEST]` builds them all (Python with bpy, numpy, scipy, pillow, trimesh, embreex, rectpack).

- `creature_kit.py`, `structure_kit.py`, `brood_parts.py`: copied from the Brood buildings thread (`claude/project-thread-nfw4eh`);
  `structure_kit.py` has one change here: `fn.must`, rows no detail level may lose.
- `works_parts.py`: beams that meet end to end, walking plates, limbs. `walls_bits.py`: the shed husk.
- `bridge.py` chitin-span, `dam.py` chitin-dam, `ramp.py` resin-ramp, `works.py` spine-stakes, husk-barricade, burrow-nest.
- `shots.py`: Blender check renders (not the game); `a+b@x,y,degrees` stands pieces together.

Files are `MODEL_PIECE_lod0..3.glb`. The pieces and their positions are those of today's game kits
(`bridge_kit.rs`, `dam_kit.rs`, `ramp_kit.rs`): bridge deck top 0.28 (plates at most 0.30), dam walkway 1.00, ramp deck 0.30,
piers down to -0.6, -1.1 and -1.7; nothing stands on the walking lane. The plain name is an assembled tile.
In the ramp kit +z is up the slope, as `ramp_kit.rs` turns it: the foot's toe is at -z, the head's hooks at +z.
Stakes, barricade: plain, `_run_b`, `_run_c`, `_half_run`, `_stage1..3`, `_damaged`, `_rubble`; the line runs along z, outside +x.
Nest: plain (closed), `_stage1`, `_burst`.
