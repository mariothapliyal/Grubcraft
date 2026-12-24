#!/bin/bash
# hand.sh sub model [like]: check a built model and copy it to the shared folder
S=${REVAMP_OUT:-/tmp/out}/$1/$2; n=$(python3 -c "import json;print(','.join(str(x) for x in json.load(open('$S/facts.json'))['tris']))")
if bash /mnt/project-files/tools/check-model $S --triangles $n ${3:+--like "$3"} > /tmp/hand_$2 2>&1; then
  D=/mnt/project-files/assets-src/revamp/wild/$1; mkdir -p $D/$2; cp $S/* $D/$2/ && echo "OK $2 $n"; grep note /tmp/hand_$2; else cat /tmp/hand_$2; fi
