#!/bin/bash
# lookkit.sh MODEL [SPACING] [TURN]: every look of a kit side by side in rows, into /tmp/look/MODEL.jpg
cd "$(dirname "$0")"; D=/tmp/out/$1; mkdir -p /tmp/look; a=($(python3 - "$D" "$1" "${2:-1.7}" "${3:--60}" "${4:-0}" <<'P'
import sys,glob,math
d,n,g,t=sys.argv[1:5]; g=float(g); f=sorted(glob.glob(f'{d}/{n}*_lod0.glb')); c=math.ceil(math.sqrt(len(f)*1.9))
for i,p in enumerate(f): print(f'{p}@{(i%c)*g},{-(i//c)*g*1.15},{t},{sys.argv[5]}')
P
)); /tmp/venv/bin/python render.py /tmp/look/$1.jpg "${a[@]}" -- view=play size=1800x1000 spp=14 dist=$(python3 -c "print(max(4.5,${2:-1.7}*${#a[@]}**.5*2.3))") 2>&1 | grep -E "^tris|Error"
