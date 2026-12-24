#!/bin/bash
# export.sh NAME...: copy finished creatures from /tmp/r to the shared revamp folder and check them there
O=/mnt/project-files/assets-src/revamp/brood
for n in "$@"; do mkdir -p $O/$n; cp /tmp/r/$n/${n}_lod[0-3].glb /tmp/r/$n/{albedo,team,normal,orm,emissive}.png $O/$n/; bash /mnt/project-files/tools/check-model $O/$n | head -4; done
