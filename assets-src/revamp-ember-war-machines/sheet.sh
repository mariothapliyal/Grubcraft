#!/bin/bash
# sheet.sh OUT  (args already rendered pngs) : stack
/tmp/w/venv/bin/python - "$@" <<'P'
import sys
from PIL import Image
a=[Image.open(f).convert('RGB') for f in sys.argv[2:]]
o=Image.new('RGB',(max(i.width for i in a),sum(i.height for i in a)));y=0
for i in a:o.paste(i,(0,y));y+=i.height
o.save(sys.argv[1])
P
