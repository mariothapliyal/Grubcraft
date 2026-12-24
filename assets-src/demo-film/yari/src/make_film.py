"""Film contact poses. python make_yari.py OUTDIR [--variants 1] [--poses stand,brace,march1,march2] [--lods 0,1,2] [--tex]
Writes OUTDIR/<A|B|C>/yari_<V>_<pose>_lod<N>.glb and yari_<V>_{albedo,normal,orm}.png"""
import sys, os, argparse
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from samurai import POSES, VARIANTS
from samurai2 import build2
from export_glb import write_glb
JIT_POSES = ('thrust1', 'thrust2', 'charge', 'pushed')
JIT = {2: (-3, 4, 5, 0.015), 3: (3, -3, -5, -0.01)}   # per-variant lean, twist, head yaw, pelvis height so three men in one pose differ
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
            orig = POSES[pose]
            if pose in JIT_POSES and v in JIT:
                dl, dt, dh, dy = JIT[v]
                POSES[pose] = P2 = dict(orig)
                P2['lean'] = orig['lean'] + dl; P2['twist'] = orig['twist'] + dt
                P2['head'] = (orig['head'][0] + dh, orig['head'][1])
                P2['pelvis'] = (orig['pelvis'][0], orig['pelvis'][1] + dy, orig['pelvis'][2])
            try:
                M, _ = build2(v, pose, lod)
            finally:
                POSES[pose] = orig
            if 'free' in POSES[pose] and POSES[pose]['free'].get('ground', True):
                lo = min(p.V[:, 1].min() for p in M.parts if p.grp != 'spear')
                for p in M.parts:
                    if p.grp != 'spear':
                        p.V[:, 1] -= lo
            bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
            assert not bad, (v, pose, lod, bad)
            t, nv = write_glb(M, f'{d}/yari_{L}_{pose}_{"hero" if lod == 3 else "lod%d" % lod}.glb', f'yari_{L}_{pose}_{"hero" if lod == 3 else "lod%d" % lod}', tex=(f'yari_{L}_albedo.png', f'yari_{L}_normal.png', f'yari_{L}_orm.png'))
            print(L, pose, lod, 'tris', t, flush=True)
