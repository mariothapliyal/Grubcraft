#!/bin/bash
# look.sh MODEL: finished close-up, and every state side by side, into /tmp/look/
cd "$(dirname "$0")"; P=/tmp/venv/bin/python; D=/tmp/out/$1; mkdir -p /tmp/look; g=${2:-2.6}
$P render.py /tmp/look/$1.jpg $D/$1_lod0.glb -- view=close size=900x1000 spp=20 2>&1 | grep -E "^tris|Error" &
$P render.py /tmp/look/$1_states.jpg $(i=0; for s in _stage1 _stage2 _stage3 "" _damaged; do [ -f $D/$1${s}_lod0.glb ] && echo "$D/$1${s}_lod0.glb@$(python3 -c "print($i*$g,$i*$g*0.3,sep=',')")"; i=$((i+1)); done) -- view=play size=1800x900 spp=12 dist=$(python3 -c "print($g*6.6)") 2>&1 | grep -E "^tris|Error" & wait
