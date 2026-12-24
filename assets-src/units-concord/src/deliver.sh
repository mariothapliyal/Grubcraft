#!/bin/bash
# deliver.sh SLUG : check a built model and copy it to the shared revamp folder
D=/mnt/project-files/assets-src/revamp/concord/$1; bash /mnt/project-files/tools/check-model /tmp/cc/out/$1 "${@:2}" | head -9; bash /mnt/project-files/tools/check-model /tmp/cc/out/$1 "${@:2}" >/dev/null 2>&1 || exit 1; mkdir -p $D; cp /tmp/cc/out/$1/* $D/; echo delivered $D
