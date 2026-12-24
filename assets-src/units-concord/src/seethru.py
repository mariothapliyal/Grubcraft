"""Where a detail level shows its missing backs: python seethru.py FOLDER SLUG LEVEL -> histogram of spots, by nearest joint"""
import sys, os, numpy as np; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bpy
from mathutils.bvhtree import BVHTree
from mathutils import Vector
from collections import Counter
from rig import Rig, accessor
d, s, L = sys.argv[1:4]; r = Rig(f'{d}/{s}_lod{L}.glb'); a = r.j['meshes'][0]['primitives'][0]; g = lambda n: accessor(r.j, r.b, a['attributes'][n])
V = g('POSITION').astype(float); W = g('WEIGHTS_0'); J = g('JOINTS_0'); F = accessor(r.j, r.b, a['indices']).reshape(-1, 3).astype(int); U = g('TEXCOORD_0')
from PIL import Image; T = np.asarray(Image.open(f'{d}/team.png').convert('L')); A = np.asarray(Image.open(f'{d}/albedo.png').convert('RGB'))
q, inv = np.unique(np.round(V, 5), axis=0, return_inverse=True); inv = inv.ravel(); par = list(range(len(q)))
def find(x):
    while par[x] != x: par[x] = par[par[x]]; x = par[x]
    return x
for f in inv[F]: a_, b_, c_ = map(find, f); par[b_] = a_; par[find(c_)] = a_
comp = np.array([find(f[0]) for f in inv[F]])
t = BVHTree.FromPolygons(V.tolist(), F.tolist()); fn = np.cross(V[F[:, 1]] - V[F[:, 0]], V[F[:, 2]] - V[F[:, 0]]); c = (V.min(0) + V.max(0)) / 2; R = np.ptp(V, axis=0).max(); C = Counter(); P = {}; tot = 0; bad = 0
for az in range(0, 360, 45):
    for el in (5, 35, 60):
        e, z = np.radians(el), np.radians(az); D = np.array([np.sin(z) * np.cos(e), np.sin(e), np.cos(z) * np.cos(e)]); X = np.array([np.cos(z), 0, -np.sin(z)]); Y = np.cross(D, X)
        for x in np.linspace(-.5, .5, 130):
            for y in np.linspace(-.5, .5, 130):
                o = c + D * R * 2 + X * x * R * .6 + Y * y * R; h = t.ray_cast(Vector(o), Vector(-D))
                if h[0] is None: continue
                tot += 1
                if fn[h[2]] @ D < 0: bad += 1; C[comp[h[2]]] += 1; P.setdefault(comp[h[2]], []).append((*h[0], h[2]))
print('see-through', round(100 * bad / max(tot, 1), 1), '%')
for k, n in C.most_common(8):
    p = np.array(P[k]); f = int(p[0, 3]); j = J[F[f, 0], np.argmax(W[F[f, 0]])]; u = U[F[p[:, 3].astype(int)]].mean(1); px = A[(u[:, 1] % 1 * (len(A) - 1)).astype(int), (u[:, 0] % 1 * (len(A) - 1)).astype(int)].mean(0).astype(int); print(n, 'hits', 'piece of', (comp == k).sum(), 'tris', r.names[j], 'mean', p[:, :3].mean(0).round(2), 'spread', p[:, :3].std(0).round(2), 'colour', px)
