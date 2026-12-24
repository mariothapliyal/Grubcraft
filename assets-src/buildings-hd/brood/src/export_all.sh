#!/bin/sh
# export_all.sh OUT: every Brood building, tower, wall and gate at its delivered texture size, four at a time
P=${PY:-/home/user/v/bin/python}; O=$1; { echo "hatchery_pit.py $O 2048"; for k in hive great-hive throne-hive; do echo "hive.py $O 4096 $k"; done
for k in pustule chrysalis-chamber moth-roost gorge queens-chamber; do echo "halls.py $O 2048 $k"; done; for k in spine-mound spine-bastion harpoon-maw harpoon-gullet acid-bloater acid-gorger; do echo "towers.py $O 2048 $k"; done
for k in resin-ridge chitin-wall thorn-bulwark; do echo "walls.py $O 2048 $k"; done; for k in spoil-bank gnawed-ditch; do echo "earthworks.py $O 2048 $k"; done; for k in maw-gate chitin-maw; do echo "gates.py $O 2048 $k"; done; } | xargs -P 4 -L 1 $P 2>&1 | grep -e Error -e BLOCK -e clear
