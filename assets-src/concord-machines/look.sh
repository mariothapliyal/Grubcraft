#!/bin/bash
# look.sh SLUG OUT.png SIZE W H view... : previews four at a time, in rows of COLS
s=$1; o=$2; export SIZE=$3 W=$4 H=$5 SPP=${SPP:-12}; shift 5; cd "$(dirname "$0")/src"; i=0; fs=""
for v in "$@"; do /tmp/venv/bin/python preview.py /tmp/cc/out/$s $s /tmp/cc/l_$$_$i.png $v >/dev/null 2>/tmp/cc/e_$i & fs="$fs /tmp/cc/l_$$_$i.png"; i=$((i+1)); [ $((i%4)) = 0 ] && wait; done; wait
/tmp/venv/bin/python -c "
import sys;from PIL import Image
n=int(sys.argv[2]);a=[Image.open(f) for f in sys.argv[3:]];w,h=a[0].size;c=Image.new('RGB',(w*min(n,len(a)),h*-(-len(a)//n)))
for i,x in enumerate(a): c.paste(x,(i%n*w,i//n*h))
c.save(sys.argv[1])" $o ${COLS:-4} $fs; rm -f /tmp/cc/l_$$_*
