"""real bones to radius maps: a skull seen from its middle, a femur, humerus and rib seen from their axes. BodyParts3D, CC BY 4.0"""
import numpy as np
import bpy
from mathutils.bvhtree import BVHTree
from mathutils import Vector
z = np.load('/mnt/project-files/assets-src/revamp/concord/_shared/bones.npz')
def join(ns):
    V, F, o = [], [], 0
    for n in ns: v, f = z[n + '|V'], z[n + '|F']; V.append(v); F.append(f + o); o += len(v)
    return np.concatenate(V), np.concatenate(F)
S = ['Frontal bone', 'Occipital bone', 'Sphenoid bone', 'Vomer', 'Mandible'] + [f'{s} {b}' for s in ('Left', 'Right') for b in ('parietal bone', 'temporal bone', 'zygomatic bone', 'nasal bone', 'maxilla')]
S += [k[:-2] for k in z.keys() if k.endswith('|V') and any(q in k.lower() for q in ('incisor', 'canine', 'molar', 'tooth'))]
def cast(V, F, C, D):                                                       # outermost hit from outside in
    t = BVHTree.FromPolygons(V.tolist(), F.tolist()); R = np.zeros(len(C))
    for i, (c, d) in enumerate(zip(C, D)):
        h = t.ray_cast(Vector(c + d * .5), Vector(-d), .5); R[i] = np.nan if h[0] is None else .5 - h[3]
    return R
def fill(R):
    for r in range(3):
        for i in range(R.shape[0]):
            b = np.isnan(R[i]) | (R[i] < 1e-4)
            if b.any() and not b.all(): x = np.arange(R.shape[1]); R[i, b] = np.interp(x[b], x[~b], R[i, ~b], period=R.shape[1])
        R = R.T if False else R
    ok = [i for i in range(len(R)) if not np.isnan(R[i]).any()]
    for i in range(len(R)):
        if i not in ok: R[i] = R[min(ok, key=lambda k: abs(k - i))]
    return R
out = {}
V, F = join(S); V = V.astype(float); print(V.min(0), V.max(0)); c0 = np.array([0, 1.535, .085]); n, m = 200, 280     # y up, face +z
a = np.linspace(0, 2 * np.pi, m, endpoint=False); p = np.linspace(.06, np.pi - .06, n)                                   # p from the crown down, a from the back round
D = np.stack([np.sin(p)[:, None] * np.sin(a + np.pi), np.sin(p)[:, None] * np.cos(a + np.pi), np.cos(p)[:, None] * np.ones(m)], -1).reshape(-1, 3)[:, [0, 2, 1]]
out['skull'] = fill(cast(V, F, np.tile(c0, (len(D), 1)), D).reshape(n, m)) / .09
for nm, k in (('femur', 'Left femur'), ('humerus', 'Left humerus'), ('tibia', 'Left tibia')):
    V, F = join([k]); V = V.astype(float); c = V.mean(0); _, _, W = np.linalg.svd(V - c, full_matrices=False); ax = W[0] * np.sign(W[0][1]); x = np.cross(ax, [0, 0, 1.]); x /= np.linalg.norm(x); y = np.cross(ax, x); h = (V - c) @ ax; L = h.max() - h.min(); n, m = 160, 96
    ts = np.linspace(.004, .996, n); a = np.arange(m) * 2 * np.pi / m; C = []; q = np.stack([(V - c) @ x, (V - c) @ y], 1)
    for t in ts:
        s = np.abs((h - h.min()) / L - t) < .02; u = q[s]; C.append((u.min(0) + u.max(0)) / 2)
    C = np.array(C); C = np.stack([np.convolve(np.pad(C[:, i], 6, mode='edge'), np.ones(13) / 13, 'valid') for i in (0, 1)], 1)
    P = c + ax * (h.min() + ts[:, None] * L) + x * C[:, :1] + y * C[:, 1:]; dd = x * np.cos(a)[:, None] + y * np.sin(a)[:, None]
    R = fill(cast(V, F, np.repeat(P, m, 0), np.tile(dd, (n, 1))).reshape(n, m)); r = np.median(R[n * 4 // 10:n * 6 // 10]); print(nm, L, r, L / r, R.max() / r); out[nm] = R / r; out[nm + '_c'] = (C - C[[0]] * (1 - ts[:, None]) - C[[-1]] * ts[:, None]) / r
np.savez_compressed('/tmp/w/src_cc/bones_maps.npz', **{k: v.astype('f4') for k, v in out.items()})
from PIL import Image
for k in ('skull', 'femur'): r = out[k]; Image.fromarray(np.uint8(255 * np.clip((r - r.min()) / (r.max() - r.min()), 0, 1))).resize((560, 400)).save(f'/tmp/w/{k}.png')
