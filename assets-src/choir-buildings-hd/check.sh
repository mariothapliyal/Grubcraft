#!/bin/bash
# check.sh MODEL [ROOT]: the project's model check, with the smaller budgets of the smaller models
D=${2:-/mnt/project-files/assets-src/revamp/choir}/$1; X=()
case $1 in resonator|siphon) X=(--triangles 12000,8000,2000,500);; light-curtain) X=(--kind wall --triangles 1000,700,300,80);; glass-wall) X=(--kind wall --triangles 1600,1000,300,80);; singing-wall) X=(--kind wall);; esac
bash /mnt/project-files/tools/check-model $D "${X[@]}" 2>&1 | grep -E "PASS|FAIL|WRONG|rror"
