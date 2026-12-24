"""ATLAS_SCALE=2 python make_hero.py OUTDIR [--which red,indigo]
Hero samurai at full quality: 4096x5120 maps (bake with ATLAS_SCALE=2 HERO_TEX=1 python -c 'import tex; tex.bake_variant(4|5, dir)'), ~370k triangles.
red   = variant 4, pose hero_cut   (blade up over the head, weight on the front foot)
indigo= variant 5, pose hero_parry (sword up to parry)"""
import sys, os, argparse, shutil
sys.path.insert(0, os.path.dirname(__file__))
import samurai
from samurai2 import build2
from export_glb import write_glb
ap = argparse.ArgumentParser()
ap.add_argument('out'); ap.add_argument('--which', default='red,indigo'); ap.add_argument('--maps', default='/tmp/film')
a = ap.parse_args()
CFG = {'red': (4, 'hero_cut', 'hero_red'), 'indigo': (5, 'hero_parry', 'hero_indigo')}
for k in a.which.split(','):
    vid, pose, name = CFG[k]
    d = f'{a.out}/{name}'
    os.makedirs(d, exist_ok=True)
    for n in ('albedo', 'normal', 'orm'):
        shutil.copy(f'{a.maps}/hero{vid}/{n}.png', f'{d}/{n}.png')
    M, _ = build2(vid, pose, 3)
    bad = [p.name for p in M.parts if not p.watertight()[0] or p.volume() <= 0]
    assert not bad, bad
    t, nv = write_glb(M, f'{d}/{name}_{pose.split("_")[1]}.glb', name)
    print(name, 'tris', t, 'verts', nv, flush=True)
