#!/bin/sh
# look.sh NAME [BIGVIEW]: one sheet, the finished building large and every other look small
P=${PY:-/home/user/v/bin/python}; O=${OUT:-/home/user/out}; N=$1; L=$(cd $O/$N; ls *_lod0.glb | sed "s/^$N//; s/_lod0.glb//" | grep . | grep -v -e _leaf -e _piece | (cat; ls | grep -q _piece && echo _pieces) | tr '\n' ',' | sed 's/,$//')
$P render_check.py $O $N /tmp/$N-a.png --red --views ${2:-front,back} --res 760 --spp 10 --cols 1 >/dev/null 2>&1 & $P render_check.py $O $N /tmp/$N-b.png --red --looks=$L --explode .4 --views front --res 500 --spp 8 --cols 2 >/dev/null 2>&1 & wait
$P -c "
from PIL import Image
a=Image.open('/tmp/$N-a.png');b=Image.open('/tmp/$N-b.png');S=Image.new('RGB',(a.width+b.width,max(a.height,b.height)));S.paste(a,(0,0));S.paste(b,(a.width,0));S.save('/tmp/$N.png')"
