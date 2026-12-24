#!/bin/bash
# usage: sheet.sh out.png res glb [views]
out=$1; res=$2; glb=$3; shift 3
export VIEWS=${1:-front,q3,side,back,above}
cd /tmp/w
rm -f sh_*.png
/tmp/venv/bin/python /home/user/grubcraft/assets-src/demo-film/samurai/src/render_views.py /tmp/w/sh.png $res $glb >/dev/null 2>&1
/tmp/venv/bin/python - <<P
from PIL import Image
import glob,os
v=os.environ['VIEWS'].split(',')
ims=[Image.open(f'/tmp/w/sh_0_{t}.png') for t in v]
W=Image.new('RGB',(sum(i.width for i in ims),ims[0].height))
x=0
for im in ims: W.paste(im,(x,0)); x+=im.width
W.save('$out')
P
