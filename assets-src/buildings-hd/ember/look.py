"""Contact sheet of finished files: python look.py DIR OUT.jpg [view:state:lod ...]   (needs bpy)"""
import sys, os, json
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from kit import render as R
from PIL import Image
d, out = sys.argv[1:3]
tag = os.path.basename(d.rstrip('/'))
f = json.load(open(f'{d}/facts.json'))
H = f['metres_max'][2]; k = max(max(f['footprint']) / 4, H / 3.9)
jobs = sys.argv[3:] or ['play:final:0', 'front:final:0', 'back:final:0', 'play:damaged:0', 'play:stage3:0', 'play:stage2:0', 'play:stage1:0', 'play:final:2', 'play:final:3']
w, h = 760, 640
ims = []
for j in jobs:
    v, st, lod = j.split(':')
    if st in ('stage1', 'stage2') and st not in f['triangles']:
        continue
    sc = R.scene(w, h, int(os.environ.get("SPP", 14)))
    R.load(d, f'{tag}{"" if st == "final" else "_" + st}_lod{lod}')
    e, t, lens = R.VIEWS[v]
    zc = H * .40
    R.VIEWS['x'] = (tuple(a * k * 1.03 + (b - b * k if False else 0) for a, b in zip(e, t)), (t[0] * k, t[1] * k, zc if v != 'top' else 0), lens * .92) if not v.startswith('close') and v not in ('roof', 'base', 'east') else (tuple(a * (k if i < 2 else 1) for i, a in enumerate(e)), tuple(a * (k if i < 2 else 1) for i, a in enumerate(t)), lens)
    p = f'{out}_{len(ims)}.png'
    R.shoot(sc, 'x', p); ims.append(Image.open(p).convert('RGB')); os.remove(p)
n = min(3, len(ims)); m = -(-len(ims) // n)
S = Image.new('RGB', (w * n, h * m))
for i, im in enumerate(ims):
    S.paste(im, (i % n * w, i // n * h))
S.save(out, quality=88)
