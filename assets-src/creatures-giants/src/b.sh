#!/bin/bash
# b.sh NAME VIEWS [RES]: build one creature and render it
P=/home/user/bvenv/bin/python; mkdir -p /tmp/r
$P units/$1.py /tmp/r/$1 2>&1 | grep -v 'Warn\|t = clamp' | cut -c1-600; $P look.py /tmp/r/$1 $1 /tmp/r/$1.png --views $2 --res ${3:-640} --spp 16 2>&1 | grep -i 'error'; true
