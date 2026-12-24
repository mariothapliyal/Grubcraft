#!/bin/sh
# export_all.sh OUT [DEST]: build all six models; with DEST, copy each there and run the game's model check
P=${PY:-/home/user/bvenv/bin/python}; O=$1; { echo "bridge.py $O 2048"; echo "dam.py $O 2048"; echo "ramp.py $O 4096"; for k in spine-stakes husk-barricade burrow-nest; do echo "works.py $O 2048 $k"; done; } | xargs -P 3 -L 1 $P 2>&1 | grep -e Error
[ -z "$2" ] && exit 0
for n in chitin-span:4000,1300,380,120 chitin-dam:5000,1700,480,190 resin-ramp:7000,2400,700,260 spine-stakes:4200,1300,360,90 husk-barricade:5500,1800,480,120 burrow-nest:3000,1000,300,80; do k=${n%%:*}; mkdir -p $2/$k; cp $O/$k/*.glb $O/$k/*.png $O/$k/facts.json $2/$k/; bash /mnt/project-files/tools/check-model $2/$k --kind prop --triangles ${n##*:}; done   # resin-ramp fails one rule only: the checker holds a 5-wide row to the 1 x 1 footprint of a ramp tile
