#!/bin/bash
# bash build.sh OUT [people...]: builds the four new hamlet people at full size, with every clip
cd "$(dirname "$0")"; export REVAMP_OUT=$1; shift; mkdir -p "$REVAMP_OUT"
for k in ${@:-reeve trader smith granny}; do
  ( python3 folk.py $k && python3 clips.py $REVAMP_OUT/folk-$k/folk-${k}_lod0.glb $REVAMP_OUT/folk-$k/folk-${k}_lod0.glb $k ) > $REVAMP_OUT/$k.log 2>&1 &
done; wait; grep -hE "tris|Error|miss" $REVAMP_OUT/*.log
