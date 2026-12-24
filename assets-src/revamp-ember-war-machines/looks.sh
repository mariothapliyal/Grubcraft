#!/bin/bash
# looks.sh slug size "look_lodN|views" ... -> /tmp/w/s2.png
cd /tmp/w; s=$1; w=$2; shift 2; i=0; f=()
for j in "$@"; do (SPP=${SPP:-8} venv/bin/python render.py /tmp/w/m$i.png $w out/$s/${s}_${j%%|*}.glb ${j#*|} >/tmp/w/m$i.log 2>&1 || tail -3 /tmp/w/m$i.log)& f+=(/tmp/w/m$i.png); i=$((i+1)); [ $((i%3)) = 0 ] && wait; done; wait; ./sheet.sh /tmp/w/s2.png "${f[@]}"
