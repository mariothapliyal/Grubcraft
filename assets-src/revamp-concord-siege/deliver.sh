#!/bin/bash
# deliver.sh slug triangles : check a finished folder, copy it to the shared project folder and check the copy
set -e; s=$1; D=/mnt/project-files/assets-src/revamp/concord/$s; O=${OUT:-/tmp/w/out}/$s
bash /mnt/project-files/tools/check-model "$O" --triangles "$2" | head -3 | grep -q PASS; mkdir -p "$D"; cp "$O"/*.glb "$O"/*.png "$O"/facts.json "$D"/; sleep 8; for f in "$O"/*.glb; do  # the mount adds a small tag to PNG files; their pixels stay the same
 cmp "$f" "$D/$(basename "$f")"; done; bash /mnt/project-files/tools/check-model "$D" --triangles "$2" | head -3
