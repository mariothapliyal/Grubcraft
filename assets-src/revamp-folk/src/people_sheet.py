"""python people_sheet.py OUT.png: the seven hamlet people, each idle, in every gesture and at work"""
import os, sys, subprocess
from concurrent.futures import ThreadPoolExecutor
from PIL import Image, ImageDraw, ImageFont
H = os.path.dirname(os.path.abspath(__file__)); W = os.environ.get('WILD', '/mnt/project-files/assets-src/revamp/wild'); C = [('Idle', 'Idle@0.05'), ('Talk (Attack)', 'Attack@0.2'), ('Greet (Attack2)', 'Attack2@0.25'), ('Cower (Block)', 'Block@0.3'), ('Repair (Hit)', 'Hit@0.25'), ('Point (Shoot)', 'Shoot@0.3'), ('Own work (Cheer)', 'Cheer@0.2'), ('Walk', 'Walk@0.05')]
P = [('Farmer', 'folk-farmer-talk'), ('Porter', 'folk-porter-talk'), ('Child', 'folk-child-talk'), ('Reeve', 'folk-reeve'), ('Trader', 'folk-trader'), ('Smith', 'folk-smith'), ('Granny', 'folk-granny')]; w, h = 330, 400
def row(p): o = f'/tmp/_row_{p[1]}.png'; subprocess.run([sys.executable, H + '/sheet.py', o, str(w), str(h), '32', '24,6', f'{W}/{p[1]}/{p[1]}_lod0.glb|' + ','.join(c[1] for c in C)], env=dict(os.environ, NOLABEL='1', LENS='96', TY='.62'), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); return Image.open(o)
R = list(ThreadPoolExecutor(3).map(row, P)); I = Image.new('RGB', (110 + w * len(C), 44 + h * len(P)), (28, 28, 30)); d = ImageDraw.Draw(I); F = ImageFont.load_default(22)
for j, c in enumerate(C): d.text((110 + j * w + 12, 10), c[0], fill='white', font=F)
for i, (p, r) in enumerate(zip(P, R)): I.paste(r, (110, 44 + i * h)); d.text((10, 44 + i * h + h // 2), p[0], fill='white', font=F)
I.save(sys.argv[1])
