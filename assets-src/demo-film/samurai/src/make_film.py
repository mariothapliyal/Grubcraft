"""python make_film.py OUTDIR [--variants 1,2,3] [--poses ..] [--lods 0,1]
Contact poses for the film: samurai_v<N>_<pose>_lod<L>.glb into OUTDIR/v<N>/ with the demo-hd maps beside them."""
import sys, os, argparse, shutil
sys.path.insert(0, os.path.dirname(__file__))
import samurai
from samurai2 import build2
from export_glb import write_glb
POSES = 'cut,parry,charge1,charge2,stagger,fall,kneel,body1,body2,body3'
ap = argparse.ArgumentParser()
ap.add_argument('out'); ap.add_argument('--variants', default='1,2,3'); ap.add_argument('--lods', default='0,1')
ap.add_argument('--poses', default=POSES); ap.add_argument('--maps', default=os.environ.get('MAPS', '/tmp/film'))
a = ap.parse_args()
for v in map(int, a.variants.split(',')):
    d = f'{a.out}/v{v}'
    os.makedirs(d, exist_ok=True)
    os.makedirs(f'{d}/indigo', exist_ok=True)
    for n in ('albedo', 'normal', 'orm'):
        shutil.copy(f'{a.maps}/red{v}/{n}.png', f'{d}/{n}.png')
        shutil.copy(f'{a.maps}/indigo{v}/{n}.png', f'{d}/indigo/{n}.png')
    for pose in a.poses.split(','):
        for lod in map(int, a.lods.split(',')):
            M, _ = build2(v, pose, lod)
            bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
            assert not bad, (v, pose, lod, bad)
            t, nv = write_glb(M, f'{d}/samurai_v{v}_{pose}_lod{lod}.glb', f'samurai_v{v}_{pose}_lod{lod}')
            print(v, pose, lod, 'tris', t, flush=True)
