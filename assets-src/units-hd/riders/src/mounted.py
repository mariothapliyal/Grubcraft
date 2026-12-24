"""Rider units: mounted.py mounted|yabusame OUT [--size 2048] [--fast]
The kit's soldier is built standing, painted, then bent into the saddle; the horse brings its own baked maps in one square."""
import sys, os, time, argparse, importlib
sys.path[:0] = [os.path.dirname(os.path.abspath(__file__)), '/tmp/w/assets-src/units-hd/src']
import numpy as np, bpy, rectpack
from PIL import Image
import build as B
from build import Chart, paint_grid, paint_mesh, rotate_n, lod_mesh, orient, PADPX
from core import Part, MeshPart
from glb import write
from seat import Seat
from tack import Horse, tack
from lods import decimate

ap = argparse.ArgumentParser(); ap.add_argument('unit'); ap.add_argument('out'); ap.add_argument('--size', type=int, default=2048); ap.add_argument('--fast', action='store_true'); ap.add_argument('--horse', default='/tmp/w/horse'); a = ap.parse_args(); t0 = time.time()
mod = importlib.import_module('unit_' + a.unit); S = a.size; HS = S * mod.HORSE_SHARE // 2048; os.makedirs(a.out, exist_ok=True)
seat = Seat(mod.OLD); H = Horse(seat.sk, f'{a.horse}/horse.npz'); men = mod.parts(); gear = tack(H, **mod.TACK) + mod.gear(H); parts = men + gear; print('parts', len(men), len(gear), round(time.time() - t0, 1), flush=True)
for p in parts:
    if isinstance(p, Part): orient(p)


def pack():
    """the horse's square sits in the corner; charts fill the L-shaped rest"""
    def go(D):
        left = [(max(int(q.wm * q.dens * D), 6) + 2 * PADPX, max(int(q.hm * q.dens * D), 6) + 2 * PADPX, i) for i, q in enumerate(parts)]; out = {}
        for x0, y0, w, h in ((HS, 0, S - HS, S), (0, HS, HS, S - HS)):
            p = rectpack.newPacker(rotation=True, sort_algo=rectpack.SORT_LSIDE, pack_algo=rectpack.MaxRectsBssf); [p.add_rect(*r) for r in left]; p.add_bin(w, h); p.pack()
            for r in (p[0] if len(p) else []): d = {q[2]: q for q in left}[r.rid]; out[r.rid] = (r.x + x0, r.y + y0, r.width, r.height, (r.width, r.height) != d[:2])
            left = [r for r in left if r[2] not in out]
            if not left: return out
    lo, hi = 100., 4000.
    for _ in range(12):
        m = (lo + hi) / 2
        if go(m): lo = m
        else: hi = m
    print('texel density %.0f px/m' % lo); return go(lo)


R = pack(); ch = [Chart(R[i], S) for i in range(len(parts))]
alb = np.full((S, S, 3), .2); nor = np.zeros((S, S, 3)); nor[..., 2] = 1; orm = np.ones((S, S, 3)); orm[..., 2] = 0; team = np.zeros((S, S)); cav = np.ones((S, S)); emi = np.zeros((S, S, 3))
for i, p in enumerate(parts):
    if isinstance(p, MeshPart): l = paint_mesh(p, ch[i], a.unit); rotate_n(l, ch[i])
    else: l = paint_grid(p, ch[i], a.unit)
    if 'e' in l: ch[i].paste(emi, l['e'])
    ch[i].paste(alb, l['a']); ch[i].paste(nor, l['n']); ch[i].paste(cav, l['o']); ch[i].paste(team, l['t']); q = np.ones(l['h'].shape + (3,)); q[..., 1] = l['r']; q[..., 2] = l['m']; ch[i].paste(orm, q)
im = lambda n: np.asarray(Image.open(f'{a.horse}/{n}.png').convert('RGB').resize((HS, HS), Image.LANCZOS), float) / 255
alb[:HS, :HS] = im('horse_albedo_' + mod.COAT); q = im('horse_normal') * 2 - 1; nor[:HS, :HS] = q / np.maximum(np.linalg.norm(q, axis=2, keepdims=True), 1e-6); orm[:HS, :HS] = im('horse_orm'); print('painted', round(time.time() - t0, 1), flush=True)
h = H.h; hm = dict(P=h['P'], N=h['N'], T=h['T'], U=h['U'] * HS / S, W=H.W, F=h['F']); n = len(men)


def join(ms):
    o = {k: np.concatenate([m[k] for m in ms]) for k in 'PNTUW'}; off = np.cumsum([0] + [len(m['P']) for m in ms]); o['F'] = np.concatenate([m['F'] + off[i] for i, m in enumerate(ms)]); o['back'] = np.concatenate([m.get('back', np.zeros(len(m['F']), bool)) for m in ms]); return o


LODS = []
for k in range(4):
    man = seat(lod_mesh(men, dict(enumerate(ch[:n])), k)); g = lod_mesh(gear, dict(enumerate(ch[n:])), k); W = np.zeros((len(g['P']), len(seat.sk.names))); np.add.at(W, (np.arange(len(W))[:, None], g['J']), g['W']); g = dict(P=g['P'], N=g['N'], T=g['T'], U=g['U'], W=W, F=g['I'], back=g['back'])
    hk = decimate(hm, getattr(mod, 'HORSE_TRIS', (10 ** 9, 3400, 1000, 380))[k]); print('lod', k, 'rider', len(man['F']), 'gear', len(g['F']), 'horse', len(hk['F']), flush=True); LODS.append(join([man, g, hk]))
b = dict(LODS[0]); b['I'] = b['F']; ao = B.bake_ao(b, S // 2 if a.fast else S, 12 if a.fast else 40)
if a.fast: ao = np.repeat(np.repeat(ao, 2, 0), 2, 1)
ao = np.clip(ao * 1.08, 0, 1); hr = orm[:HS, :HS, 0].copy(); orm[..., 0] = np.clip((.12 + .88 * ao) * cav, 0, 1); orm[:HS, :HS, 0] = np.minimum(hr, orm[:HS, :HS, 0] * .5 + .5 * np.minimum(hr, 1)); alb *= (.72 + .28 * np.clip(ao * cav * 1.1, 0, 1))[..., None]
sv = lambda n, x: Image.fromarray((np.clip(x, 0, 1) * 255 + .5).astype('u1')).save(f'{a.out}/{n}.png'); sv('albedo', alb); sv('normal', nor * .5 + .5); sv('orm', orm); sv('team', team); TX = ('albedo.png', 'normal.png', 'orm.png') + (('emissive.png',) if emi.any() else ())
if emi.any(): sv('emissive', emi)
for k, m in enumerate(LODS): write(f'{a.out}/{mod.MODEL}_lod{k}.glb', mod.MODEL, seat.sk, m, clips=k == 0, tex=TX)
if hasattr(mod, 'FIX'): import subprocess; subprocess.check_call([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), 'fixclips.py'), f'{a.out}/{mod.MODEL}_lod0.glb', *mod.FIX])
print('done', round(time.time() - t0, 1))
