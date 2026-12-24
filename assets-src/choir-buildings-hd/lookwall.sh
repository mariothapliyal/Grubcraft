#!/bin/bash
# lookwall.sh WALL: a line of its pieces, turned to face the camera, into /tmp/look/WALL.jpg
cd "$(dirname "$0")"; D=/tmp/out/$1; a=(); i=0; mkdir -p /tmp/look
for s in _end_post,0 "",0.5 _post,1 _run_b,1.5 _run_c,2.5 _post,3 _cracked,3.5 _battlements_lost,4.5 _partial_gap,5.5 _breach,6.5 _end_post,7 _dropped,7.9; do n=${s%,*}; x=${s#*,}; a+=("$D/$1${n}_lod${3:-0}.glb@$(python3 -c "print($x-4)"),0,${2:--90}"); done
/tmp/venv/bin/python render.py /tmp/look/$1.jpg "${a[@]}" -- view=play size=1800x700 spp=16 dist=${4:-11} 2>&1 | grep -E "^tris|Error"
