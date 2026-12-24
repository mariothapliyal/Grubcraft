#!/bin/bash
# deliver.sh SLUG TRIANGLES : check a built model, copy it to the shared revamp folder, check the copy
D=/mnt/project-files/assets-src/revamp/concord/$1; C="bash /mnt/project-files/tools/check-model"
$C /tmp/cc/out/$1 --triangles $2 > /tmp/cc/chk 2>&1 || { cat /tmp/cc/chk; exit 1; }
mkdir -p $D; cp /tmp/cc/out/$1/* $D/; for f in $D/*.glb; do cmp $f /tmp/cc/out/$1/$(basename $f); done; $C $D --triangles $2 | head -8
