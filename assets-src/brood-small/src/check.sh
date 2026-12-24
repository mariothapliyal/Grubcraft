#!/bin/bash
# build one creature and render it: check.sh NAME [views] [res] ; output in /tmp/out
O=/tmp/out; m=$1; python3 $m.py $O/$m 2>&1 | grep -E "tri|holes|Error|line"; python3 render_check.py $O/$m $m $O/$m.png --views ${2:-q,back,head,top} --res ${3:-640} --spp 12 >/dev/null 2>&1
