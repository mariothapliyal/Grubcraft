"""sheet.py OUT.png TILE NAME... : the finished look of several buildings, front three-quarter, plus damaged and rubble, a row a building"""
import subprocess, sys, os
from PIL import Image
P = sys.executable; O = os.environ.get('OUTDIR', '/home/user/out'); L = os.environ.get('LOOKS', ',_damaged,_stage3,_rubble'); V = os.environ.get('VIEWS', 'front'); r = int(sys.argv[2]); rows = []
q = [subprocess.Popen([P, 'render_check.py', O, n, f'/tmp/sh-{n}.png', '--red', '--looks=' + L, '--views', V, '--res', str(r), '--spp', '8', '--cols', '10', '--explode', '.3', '--ground', os.environ.get('GROUND', '0')], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) for n in sys.argv[3:]]
for p in q: p.wait()
I = [Image.open(f'/tmp/sh-{n}.png') for n in sys.argv[3:]]; S = Image.new('RGB', (max(i.width for i in I), sum(i.height for i in I))); y = 0
for i in I: S.paste(i, (0, y)); y += i.height
S.save(sys.argv[1])
