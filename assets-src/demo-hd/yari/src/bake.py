import sys, time, os, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import yari, assemble as A, tex
from PIL import Image
OUT = sys.argv[2] if len(sys.argv) > 2 else '..'
def bake_variant(v, out):
    cfg = yari.VARIANTS[v]
    parts, J = yari.build(cfg, 'stand')
    rects, d = A.pack(parts)
    t = time.time(); maps = tex.bake_atlas(parts, rects, d, cfg, J); print(v, 'baked', round(time.time() - t, 1), 's density', round(d))
    os.makedirs(out, exist_ok=True)
    tex.save_maps(f'{out}/yari_{v}', *maps)
if __name__ == '__main__':
    bake_variant(sys.argv[1], OUT)
