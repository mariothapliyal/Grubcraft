# Carrion Concord siege machines (graphics revamp)

Corpse Flinger and Bone Belfry. Not wired into the game. Models: project files, `assets-src/revamp/concord/{corpse-flinger,bone-belfry}/`.

- Uses the kit in `../revamp-ember-war-machines` (parts, atlas, baker, exporter, looks). Put its path in `WM_KIT` (the scripts default to `/tmp/w/src_wm`) and today's game models in `REF_DIR/<slug>/<slug>.glb`.
- `run.py corpse_flinger OUT`, `run.py bone_belfry OUT`; then `deliver.sh <slug> <triangles>` runs the check and copies.
- `concord.py`: materials (bone, coffin lacquer with gilt and tallies, verdigris, ledger boards, shroud, mint light) and shapes (skull, long bones, coffins, chains, locks, lanterns, pennants, hung cloth).
- `bones_prep.py` turns real bones into radius maps (`bones_maps.npz`); it reads the Concord thread's `_shared/bones.npz`.
- `dock.py`: the Belfry's leaf stops about 7 degrees above level instead of 19 below, to clear parapets that stand to 4.37 m. Only the Bridge turn in `Bb_Attack` changes; every other clip is the game's own.
- Belfry looks: `stage1..3`, `damaged`, `piece1..4` (each piece centred on itself; `facts.json` gives its place in the tower).
- Triangles: Flinger 29,702 / 8,768 / 2,440 / 800; Belfry 39,374 / 14,060 / 3,704 / 1,838.

Credits: skull and long bones from BodyParts3D, (c) The Database Center for Life Science, CC BY 4.0. Wood, cloth, leather and metal scans from ambientCG, CC0.
