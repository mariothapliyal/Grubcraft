"""check_joints.py MODELS_DIR: every open side of every finished piece has exactly the layout's section, at every level,
and nothing stands more than 0.04 above a bank's surface or above the causeway's deck. Heights in tiles."""
import glob, os, sys
import numpy as np, trimesh
BANK = [(0, .5), (.18, .5), (.58, 0)]; DITCH = [(0, -.5), (.24, -.5), (.44, 0), (.52, .05), (.60, 0)]
FLAT = [(0, -.5), (.5, -.5)]
N, S, E, W = (0, 0, -1), (0, 0, 1), (1, 0, 0), (-1, 0, 0)
OPEN = {'': (N, S), 'b': (N, S), 'damaged': (N, S), 'end': (N,), 'corner': (S, E), 'tee': (N, S, E), 'cross': (N, S, E, W), 'side': (N, S), 'middle': (N, S),
        'side-end': (N, E), 'side-end-b': (N, W), 'middle-end': (N, E, W)}
bad = n = 0
def top(P, F, X, q):
    """highest surface under each point of q (x, z)"""
    m = trimesh.Trimesh(P, F, process=False)
    o = np.c_[q[:, 0], np.full(len(q), 2.), q[:, 1]]
    loc, ray, _ = m.ray.intersects_location(o, np.tile([0, -1., 0], (len(o), 1)), multiple_hits=False)
    z = np.full(len(q), np.nan); z[ray] = loc[:, 1]
    return z
for kit, sec in (('earth-bank', BANK), ('moat', DITCH)):
    for look, opens in OPEN.items():
        for lod in range(4):
            f = f'{sys.argv[1]}/{kit}/{kit}{"_" + look if look else ""}_lod{lod}.glb'
            if not os.path.exists(f):
                continue
            m = trimesh.load(f, force='mesh', process=False)
            for o in opens:
                o = np.array(o, float); A = np.array((o[2], 0, -o[0]))
                t = np.linspace(-.4995, .4995, 41) if kit == 'moat' else np.linspace(-.47, .47, 39)
                q = o[None] * .4999 + A * t[:, None]
                z = top(m.vertices, m.faces, None, q[:, (0, 2)])
                want = np.interp(np.abs(t), *np.array(sec).T)
                if look.startswith(('side', 'middle')):      # the open half is flat bed
                    x, zz = q[:, 0], q[:, 2]
                    walls = [np.interp(np.maximum(v, 0), *np.array(DITCH).T) for v, on in
                             ((-x, look in ('side', 'side-end')), (x, look == 'side-end-b'), (zz, 'end' in look)) if on]
                    want = np.max(walls + [np.full(len(t), -.5)], 0)
                d = np.nanmax(np.abs(z - want)); n += 1
                if d > .012 or np.isnan(z).any():
                    bad += 1; print('WRONG', os.path.basename(f), 'side', o, 'off by', round(float(d), 3), 'holes', int(np.isnan(z).sum()))
    g = np.stack(np.meshgrid(np.linspace(-.57, .57, 90), np.linspace(-.49, .49, 80)), -1).reshape(-1, 2)
    for look in (('', 'b') if kit == 'earth-bank' else ('causeway',)):
        m = trimesh.load(f'{sys.argv[1]}/{kit}/{kit}{"_" + look if look else ""}_lod0.glb', force='mesh', process=False)
        z = top(m.vertices, m.faces, None, g)
        over = np.nanmax(z - (np.interp(np.abs(g[:, 0]), *np.array(BANK).T) if kit == 'earth-bank' else .03))
        print(kit, look or 'straight', 'stands at most', round(float(over), 3), 'above the way'); bad += over > .0405
print(n, 'open sides checked,', bad, 'wrong'); sys.exit(bad > 0)
