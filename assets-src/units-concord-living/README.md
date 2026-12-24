# Living Concord soldiers: Crossbow Auditors and Debt Collectors

- `auditors.py`, `debt_collectors.py`: one unit each. `horse.py`: the skeletal horse, face armour, caparison and saddle. `coat.py`: coats,
  hats, ruff, sash, shadows baked in the held pose, and the clip corrections.
- Kits, on their own branches: `assets-src/units-hd` (`claude/project-thread-hswuuu`, set `FOLK_KIT` to its `concord` folder) and
  `assets-src/units-concord/src` (`claude/project-thread-mhmw20`, set `CONCORD_KIT`). Fetch sources as their READMEs say.
- Build: `python debt_collectors.py OUT` (about 4 minutes; `RES=1024` for a 2 minute look). Finished files:
  `/mnt/project-files/assets-src/revamp/concord/{crossbow-auditors,debt-collectors}/`.
- The crossbow's 20 degree dip, the lance's line, their lengths and grips are the current game's, so shared fight moves still line up.
- Clips changed in the new lod0 files only, lengths kept. Auditor: crossbow follows the right hand in Cheer, Hit, Die. Collector: horse
  rears up instead of diving in Attack2 and Cheer, the rider's legs stay in the saddle in every clip, Die ends on the ground.
- Fight library: `held('debt-collectors-staggers.glb copy', 'S_Stagger_A', ['S_Stagger_A', 'S_Stagger_B'], {'R': 'Weapon'})` made
  `staggers/debt-collectors-staggers-fixed.glb` (lance stays in the hand). The kill clip needed nothing.
- Rider's boots are weighted to LowerLeg: this rig leaves the Foot joints on the ground.

Credits: MakeHuman (CC0), ambientCG (CC0). The horse's back, neck, leg and shoulder bones: BodyParts3D, (c) The Database Center for Life Science, CC Attribution 4.0 International.
