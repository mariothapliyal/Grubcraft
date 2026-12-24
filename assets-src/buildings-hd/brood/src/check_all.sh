#!/bin/sh
# check_all.sh OUT [names]: the game's model check on every folder
O=$1; shift; for n in ${*:-$(ls $O)}; do
case $n in hive|great-hive|throne-hive) k="--kind building --triangles 40000,12000,3000,700";; spine*|harpoon*|acid*) k="--kind tower";; resin*|chitin-wall|thorn*) k="--kind wall";; *maw) k="--kind gate";; *) k="--kind building";; esac
bash /mnt/project-files/tools/check-model $O/$n $k | grep -e PASS -e FAIL -e WRONG | grep -v painted | sed "s/^  /    /"; done
