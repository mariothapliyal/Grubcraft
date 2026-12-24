# Carrion Concord people

Living and armoured human units for the Concord, on their own game rigs, in the materials of `assets-src/units-concord/src` (set
`CONCORD_KIT` to that folder; its branch is `claude/project-thread-mhmw20`). Sources: run `../src/fetch.sh` and the kit's `fetch_scans.py`.

- `folk.py`: the MakeHuman body on a Concord rig. `U2` is the kit's `Unit` plus a per-point tint (`face+`, `eye+`) and one-sided cloth
  (`single=True`). `Folk(U, letter, shape, skin photo, tan)` then `grip` first (closes a hand on a line fixed to a bone, as a clip holds
  it), `head`, `hair`, `beard`, `tache`, `hand`, `forearm`, `sleeve`, `shirt`, `trousers`, `boots`, `ring` (belts, skirts, plates that
  follow the trunk). `band`, `buckle`, `soften` (clean cut edges), `mend` (turns inside-out closed bits; the kit's lantern needs it).
- `militia.py`: Grubfolk Militia. `wardens.py`: Gravewardens (kit skeleton for the hands, plate over the body).
- Build: `python militia.py OUT` (`RES=1024` for a quick look, about 1 minute; 2 minutes at 2K). Needs `/tmp/cc/out` to exist.
- `../tools/fix_held.py OUT/x_lod0.glb IDLE Cheer Hit Die`: the current game leaves shield and weapon in the air in those moves; this
  ties them to the hands and lays them on the ground. Run it after every build, on the new file only.
- `../src/checkclips.py x_lod0.glb`: foot height and stretch in every clip.

The body is one letter of cache key (`m`, `w`): give each new unit its own letter.
Credits: MakeHuman (CC0), ambientCG (CC0). Gravewardens: BodyParts3D, (c) The Database Center for Life Science, CC Attribution 4.0 International.

## Hamlet units

`grubfolk.py` holds what the hamlets' own people share (coat, cape, belt, shaft, shield, helmets). `village_guard.py`, `town_watch.py` and
`bazaar_guard.py` use the Militia's rig, clips and spear line; `slingers.py` uses the Crossbow Auditors' rig and clips.
After a build run `tools/fix_held.py` (and for the Slingers `tools/sling_move.py` after it, which replaces the crossbow shot with a sling throw) (Idle, then Cheer, Hit, Die); for the Slingers pass `lay:Auditor_Die` so the staff ends on the ground.
