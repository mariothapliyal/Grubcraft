#!/bin/bash
# hand.sh sub model [like]: check a built model, copy it to the shared folder
S=/tmp/hand/$2; rm -rf "$S"; mkdir -p "$S"; B=${REVAMP_OUT:-/tmp/out}/$1; cp $B/$2/* $S/; cd "$(dirname "$0")"
n=$(python3 -c "import json;print(','.join(str(x) for x in json.load(open('$S/facts.json'))['tris']))")
D=/mnt/project-files/assets-src/revamp/wild/$2
if bash /mnt/project-files/tools/check-model $S --triangles $n ${3:+--like "$3"} ${KIND:+--kind $KIND} > /tmp/hand_$2 2>&1; then mkdir -p $D; cp $S/* $D/ && echo "OK $2 $n"; grep note /tmp/hand_$2; else echo "FAIL $2"; cat /tmp/hand_$2; fi
