#!/bin/bash
# shots.sh FOLDER SLUG OUT.png view... : previews, two at a time, side by side
d=$1; s=$2; o=$3; shift 3; i=0; fs=""; for v in "$@"; do SPP=${SPP:-14} /tmp/venv/bin/python "$(dirname "$0")/preview.py" $d $s /tmp/cc/_s$$_$i.png $v >/dev/null 2>/tmp/cc/_s_err_$i & fs="$fs /tmp/cc/_s$$_$i.png"; i=$((i+1)); [ $((i%2)) = 0 ] && wait; done; wait
/tmp/venv/bin/python -c "
import sys;from PIL import Image
a=[Image.open(f) for f in sys.argv[2:]];c=Image.new('RGB',(sum(x.width for x in a),max(x.height for x in a)));x=0
for i in a: c.paste(i,(x,0));x+=i.width
c.save(sys.argv[1])" $o $fs
