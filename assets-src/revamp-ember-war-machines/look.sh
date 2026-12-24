#!/bin/bash
# look.sh slug size "clip|views" ... -> /tmp/w/s.png. @N selects a detail level
cd /tmp/w; s=$1; w=$2; shift 2; i=0; f=(); 
for j in "$@"; do c=${j%%|*}; v=${j#*|}; l=0; [[ $c == @* ]] && { l=${c#@}; c=; }; (CLIP=$c SPP=${SPP:-10} venv/bin/python render.py /tmp/w/k$i.png $w out/$s/${s}_lod$l.glb $v >/tmp/w/k$i.log 2>&1 || tail -3 /tmp/w/k$i.log)& f+=(/tmp/w/k$i.png); i=$((i+1)); [ $((i%3)) = 0 ] && wait; done; wait; ./sheet.sh /tmp/w/s.png "${f[@]}"
