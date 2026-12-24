#!/bin/bash
# trip.sh W H then lines on stdin "cam|model specs": render each, stack two across
i=0; W=$1; H=$2; while IFS='|' read -r c m; do SPP=${SPP:-12} timeout 110 python3 show.py /tmp/t$i.png $W $H $c $m >/dev/null 2>&1 & i=$((i+1)); done; wait
python3 - $i $W $H <<'P'
import sys; from PIL import Image
n,w,h=map(int,sys.argv[1:4]); I=Image.new('RGB',(w*min(n,2),h*((n+1)//2)))
for k in range(n):
    try: I.paste(Image.open(f'/tmp/t{k}.png').convert('RGB'),(k%2*w,k//2*h))
    except Exception as e: print(k,e)
I.save('/tmp/q.png')
P
