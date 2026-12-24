"""Film contact poses. python make_yari.py OUTDIR [--variants 1] [--poses stand,brace,march1,march2] [--lods 0,1,2] [--tex]
Writes OUTDIR/<A|B|C>/yari_<V>_<pose>_lod<N>.glb and yari_<V>_{albedo,normal,orm}.png"""
import sys, os, argparse
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from samurai import POSES, VARIANTS
from samurai2 import build2
from export_glb import write_glb
ap = argparse.ArgumentParser()
ap.add_argument('out'); ap.add_argument('--variants', default='1,2,3'); ap.add_argument('--lods', default='0,1,2')
ap.add_argument('--poses', default=','.join(POSES)); ap.add_argument('--tex', action='store_true')
a = ap.parse_args()
for v in map(int, a.variants.split(',')):
    L = VARIANTS[v]['name']
    d = f'{a.out}/{L}'
    os.makedirs(d, exist_ok=True)
    if a.tex:
        from tex import bake_variant
        bake_variant(v, d)
        for k in ('albedo', 'normal', 'orm'):
            os.replace(f'{d}/{k}.png', f'{d}/yari_{L}_{k}.png')
    for pose in a.poses.split(','):
        for lod in map(int, a.lods.split(',')):
            M, _ = build2(v, pose, lod)
            if 'free' in POSES[pose] and POSES[pose]['free'].get('ground', True):
                lo = min(p.V[:, 1].min() for p in M.parts if p.grp != 'spear')
                for p in M.parts:
                    if p.grp != 'spear':
                        p.V[:, 1] -= lo
            bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
            assert not bad, (v, pose, lod, bad)
            t, nv = write_glb(M, f'{d}/yari_{L}_{pose}_lod{lod}.glb', f'yari_{L}_{pose}_lod{lod}', tex=(f'yari_{L}_albedo.png', f'yari_{L}_normal.png', f'yari_{L}_orm.png'))
            print(L, pose, lod, 'tris', t, flush=True)
