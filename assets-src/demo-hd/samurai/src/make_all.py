"""python make_all.py OUTDIR [variants] [--tex] [--lods 0,1,2] -- builds glbs (+textures)"""
import sys, os, argparse
sys.path.insert(0, os.path.dirname(__file__))
from samurai import POSES
from samurai2 import build2
from export_glb import write_glb
ap = argparse.ArgumentParser()
ap.add_argument('out'); ap.add_argument('--variants', default='1,2,3'); ap.add_argument('--lods', default='0,1,2')
ap.add_argument('--poses', default=','.join(POSES)); ap.add_argument('--tex', action='store_true')
a = ap.parse_args()
for v in map(int, a.variants.split(',')):
    d = f'{a.out}/v{v}'
    os.makedirs(d, exist_ok=True)
    if a.tex:
        from tex import bake_variant
        bake_variant(v, d)
    for pose in a.poses.split(','):
        for lod in map(int, a.lods.split(',')):
            M, _ = build2(v, pose, lod)
            bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
            assert not bad, bad
            t, nv = write_glb(M, f'{d}/samurai_v{v}_{pose}_lod{lod}.glb', f'samurai_v{v}_{pose}_lod{lod}')
            print(v, pose, lod, 'tris', t, 'verts', nv, flush=True)
